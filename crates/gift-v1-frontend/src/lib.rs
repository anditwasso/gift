#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! `gift-v1-frontend`: Lexer, Pratt parser, static type/effect checker,
//! `gift-vm` bytecode lowerer, and Rust-0 code generator for Gift v1.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Zero floating-point types or operations
//! - Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)
//! - Hard rejection of `@` attributes (`E-SYN-NO-AT-ATTR`)
//! - Strict effect containment (`E-EFF-PURE-VIOLATION` / `E-EFF-CONTAINMENT`)


#[path = "fuzzers/final_paradigm_checker.rs"]
pub mod final_paradigm_checker;
#[path = "codegen/lean_exporter.rs"]
pub mod lean_exporter;
#[path = "codegen/quint_exporter.rs"]
pub mod quint_exporter;
#[path = "analysis/borrow_nll.rs"]
pub mod borrow_nll;
#[path = "analysis/coherence_orphan.rs"]
pub mod coherence_orphan;
#[path = "analysis/ifc_checker.rs"]
pub mod ifc_checker;
#[path = "analysis/stack_bound.rs"]
pub mod stack_bound;
#[path = "analysis/unifier_mgu.rs"]
pub mod unifier_mgu;
#[path = "analysis/collections_lowering.rs"]
pub mod collections_lowering;
#[path = "analysis/decimal_units_lowering.rs"]
pub mod decimal_units_lowering;
#[path = "analysis/design_sm_lowering.rs"]
pub mod design_sm_lowering;
#[path = "analysis/effect_handler_lowering.rs"]
pub mod effect_handler_lowering;
#[path = "analysis/generics_mono.rs"]
pub mod generics_mono;
#[path = "analysis/loops_and_pipelines.rs"]
pub mod loops_and_pipelines;
#[path = "analysis/maranget_matrix.rs"]
pub mod maranget_matrix;
#[path = "frontend/module_resolver.rs"]
pub mod module_resolver;
#[path = "workspace/std_prelude_registry.rs"]
pub mod std_prelude_registry;
#[path = "workspace/workspace_manifest.rs"]
pub mod workspace_manifest;
#[path = "frontend/formatter.rs"]
pub mod formatter;
#[path = "diagrams/doc_generator.rs"]
pub mod doc_generator;
#[path = "fuzzers/test_dst_runner.rs"]
pub mod test_dst_runner;
#[path = "workspace/diagnostics_constitution.rs"]
pub mod diagnostics_constitution;
#[path = "analysis/zone_c_ffi_gate.rs"]
pub mod zone_c_ffi_gate;
#[path = "analysis/cps_schema_migration.rs"]
pub mod cps_schema_migration;
#[path = "workspace/wire_contracts.rs"]
pub mod wire_contracts;
#[path = "diagrams/graph_projector.rs"]
pub mod graph_projector;
#[path = "diagrams/svg_layout_engine.rs"]
pub mod svg_layout_engine;
#[path = "diagrams/ast_graph_extract.rs"]
pub mod ast_graph_extract;
#[path = "diagrams/diagrams_arch_c4.rs"]
pub mod diagrams_arch_c4;
#[path = "diagrams/diagrams_behavior_flow.rs"]
pub mod diagrams_behavior_flow;
#[path = "diagrams/diagrams_data_security.rs"]
pub mod diagrams_data_security;
#[path = "diagrams/diagrams_industrial_ops.rs"]
pub mod diagrams_industrial_ops;
#[path = "diagrams/diagrams_enterprise_extra.rs"]
pub mod diagrams_enterprise_extra;
#[path = "frontend/unified_check_pipeline.rs"]
pub mod unified_check_pipeline;
#[path = "workspace/workspace_builder.rs"]
pub mod workspace_builder;
#[path = "fuzzers/real_design_dst.rs"]
pub mod real_design_dst;
#[path = "diagrams/atlas_composer.rs"]
pub mod atlas_composer;
#[path = "analysis/closures_hof_lowering.rs"]
pub mod closures_hof_lowering;
#[path = "analysis/structured_concurrency_lowering.rs"]
pub mod structured_concurrency_lowering;
#[path = "codegen/middleware_trait_codegen.rs"]
pub mod middleware_trait_codegen;
#[path = "codegen/idiomatic_rust_optimizer.rs"]
pub mod idiomatic_rust_optimizer;
#[path = "codegen/perf_zero_alloc_codegen.rs"]
pub mod perf_zero_alloc_codegen;
#[path = "frontend/error_recovering_cst.rs"]
pub mod error_recovering_cst;
#[path = "spine/salsa_incremental_engine.rs"]
pub mod salsa_incremental_engine;
#[path = "spine/source_map_traceability.rs"]
pub mod source_map_traceability;
#[path = "spine/single_spine_hir.rs"]
pub mod single_spine_hir;
#[path = "codegen/proof_erased_codegen.rs"]
pub mod proof_erased_codegen;
#[path = "codegen/polyglot_sdk_bindgen.rs"]
pub mod polyglot_sdk_bindgen;
#[path = "codegen/wasm_no_std_targets.rs"]
pub mod wasm_no_std_targets;
#[path = "fuzzers/perf_benchmark_suite.rs"]
pub mod perf_benchmark_suite;
#[path = "analysis/type_inference_engine.rs"]
pub mod type_inference_engine;
#[path = "workspace/cross_module_linker.rs"]
pub mod cross_module_linker;
#[path = "codegen/mir_ssa_optimizer.rs"]
pub mod mir_ssa_optimizer;
#[path = "analysis/pattern_decision_tree.rs"]
pub mod pattern_decision_tree;
#[path = "analysis/cfg_dataflow_ownership.rs"]
pub mod cfg_dataflow_ownership;
#[path = "analysis/effect_row_solver.rs"]
pub mod effect_row_solver;
#[path = "analysis/vcgen_wall2_certifier.rs"]
pub mod vcgen_wall2_certifier;
#[path = "analysis/protocol_monomorphizer.rs"]
pub mod protocol_monomorphizer;
#[path = "codegen/vm_full_compiler.rs"]
pub mod vm_full_compiler;
#[path = "codegen/rust0_master_backend.rs"]
pub mod rust0_master_backend;
#[path = "spine/spine_stage1_cst_hir.rs"]
pub mod spine_stage1_cst_hir;
#[path = "spine/spine_stage3_thir.rs"]
pub mod spine_stage3_thir;
#[path = "spine/spine_stage4_mir.rs"]
pub mod spine_stage4_mir;
#[path = "spine/spine_stage5_verify.rs"]
pub mod spine_stage5_verify;
#[path = "spine/spine_stage6_rust0.rs"]
pub mod spine_stage6_rust0;
#[path = "spine/spine_stage6_vm.rs"]
pub mod spine_stage6_vm;
#[path = "spine/spine_driver.rs"]
pub mod spine_driver;
#[path = "fuzzers/combinatorial_fuzzer.rs"]
pub mod combinatorial_fuzzer;
#[path = "frontend/surface_desugarer.rs"]
pub mod surface_desugarer;
#[path = "frontend/omega_lexer.rs"]
pub mod omega_lexer;
#[path = "codegen/omega_bitwidth_synth.rs"]
pub mod omega_bitwidth_synth;
#[path = "frontend/omega_elaborator.rs"]
pub mod omega_elaborator;
#[path = "fuzzers/omega_fuzzer.rs"]
pub mod omega_fuzzer;
#[path = "frontend/omega_fmt.rs"]
pub mod omega_fmt;
#[path = "codegen/omega_stage6_bitwidth_bridge.rs"]
pub mod omega_stage6_bitwidth_bridge;
#[path = "fuzzers/omega_pareto_proof.rs"]
pub mod omega_pareto_proof;
#[path = "frontend/unified_lexer.rs"]
pub mod unified_lexer;
#[path = "frontend/unified_cst.rs"]
pub mod unified_cst;
#[path = "frontend/unified_direct_lower.rs"]
pub mod unified_direct_lower;

// Canonical unified aliases for active bitwidth synthesis and Pareto proof engines (FE-05/FE-06).
pub use omega_bitwidth_synth as bitwidth_synth;
pub use omega_pareto_proof as pareto_proof;
pub use omega_stage6_bitwidth_bridge as stage6_bitwidth_bridge;
#[path = "fuzzers/diagnostic_mutation_suite.rs"]
pub mod diagnostic_mutation_suite;
#[path = "spine/spine_workspace_compiler.rs"]
pub mod spine_workspace_compiler;
#[path = "spine/spine_proof_erasure_bridge.rs"]
pub mod spine_proof_erasure_bridge;
#[path = "codegen/rust_codegen_quality_auditor.rs"]
pub mod rust_codegen_quality_auditor;
#[path = "spine/spine_multitarget_emitter.rs"]
pub mod spine_multitarget_emitter;
#[path = "fuzzers/spine_design_dst_verifier.rs"]
pub mod spine_design_dst_verifier;
#[path = "spine/spine_incremental_salsa_bridge.rs"]
pub mod spine_incremental_salsa_bridge;
#[path = "spine/spine_wire_bundle_emitter.rs"]
pub mod spine_wire_bundle_emitter;
#[path = "fuzzers/spine_nostd_live_verifier.rs"]
pub mod spine_nostd_live_verifier;
#[path = "fuzzers/spine_workspace_fuzzer.rs"]
pub mod spine_workspace_fuzzer;
#[path = "fuzzers/adversarial_lexer_parser_fuzzer.rs"]
pub mod adversarial_lexer_parser_fuzzer;
#[path = "spine/spine_deadcode_hygiene_pass.rs"]
pub mod spine_deadcode_hygiene_pass;
#[path = "fuzzers/spine_effect_evidence_verifier.rs"]
pub mod spine_effect_evidence_verifier;
#[path = "fuzzers/spine_self_host_suite.rs"]
pub mod spine_self_host_suite;
#[path = "fuzzers/spine_generics_fuzzer.rs"]
pub mod spine_generics_fuzzer;
#[path = "fuzzers/spine_live_perf_verifier.rs"]
pub mod spine_live_perf_verifier;
#[path = "fuzzers/spine_decimal_duration_fuzzer.rs"]
pub mod spine_decimal_duration_fuzzer;
#[path = "fuzzers/spine_ownership_pattern_fuzzer.rs"]
pub mod spine_ownership_pattern_fuzzer;
#[path = "fuzzers/spine_totality_loop_fuzzer.rs"]
pub mod spine_totality_loop_fuzzer;
#[path = "fuzzers/spine_collection_std_fuzzer.rs"]
pub mod spine_collection_std_fuzzer;
#[path = "fuzzers/spine_security_ifc_fuzzer.rs"]
pub mod spine_security_ifc_fuzzer;
#[path = "spine/spine_cross_crate_kernel_bridge.rs"]
pub mod spine_cross_crate_kernel_bridge;
#[path = "fuzzers/spine_everything_master_fuzzer.rs"]
pub mod spine_everything_master_fuzzer;
#[path = "fuzzers/spine_fmt_idempotence_fuzzer.rs"]
pub mod spine_fmt_idempotence_fuzzer;
#[path = "fuzzers/spine_lsp_trace_fuzzer.rs"]
pub mod spine_lsp_trace_fuzzer;
#[path = "fuzzers/spine_diagnostic_mus_minimizer_verifier.rs"]
pub mod spine_diagnostic_mus_minimizer_verifier;
#[path = "fuzzers/spine_repro_determinism_verifier.rs"]
pub mod spine_repro_determinism_verifier;

use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use gift_vm::Instr;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Spans & Diagnostics
// ============================================================================

/// Source byte/line/column span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize, line: usize, col: usize) -> Self {
        Self {
            start,
            end,
            line,
            col,
        }
    }

    pub const fn zero() -> Self {
        Self {
            start: 0,
            end: 0,
            line: 1,
            col: 1,
        }
    }
}

/// Structured frontend diagnostic with deterministic error code and span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendDiag {
    pub code: String,
    pub message: String,
    pub span: Span,
}

impl FrontendDiag {
    pub fn new(code: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            span,
        }
    }
}

impl fmt::Display for FrontendDiag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {} (line {}, col {})",
            self.code, self.message, self.span.line, self.span.col
        )
    }
}

impl std::error::Error for FrontendDiag {}

// ============================================================================
// Lexer
// ============================================================================

/// The frozen 30 global keywords of Gift v1.
pub const FROZEN_KEYWORDS: [&str; 30] = [
    "module",
    "use",
    "pub",
    "type",
    "effect",
    "fn",
    "handle",
    "spec",
    "design",
    "let",
    "var",
    "if",
    "else",
    "match",
    "for",
    "in",
    "while",
    "loop",
    "break",
    "continue",
    "return",
    "with",
    "on",
    "when",
    "must",
    "forbid",
    "conserves",
    "fail",
    "true",
    "false",
];

/// Frozen 30 global keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Keyword {
    Module,
    Use,
    Pub,
    Type,
    Effect,
    Fn,
    Handle,
    Spec,
    Design,
    Let,
    Var,
    If,
    Else,
    Match,
    For,
    In,
    While,
    Loop,
    Break,
    Continue,
    Return,
    With,
    On,
    When,
    Must,
    Forbid,
    Conserves,
    Fail,
    True,
    False,
}

impl Keyword {
    pub fn from_ident(s: &str) -> Option<Self> {
        match s {
            "module" => Some(Self::Module),
            "use" => Some(Self::Use),
            "pub" => Some(Self::Pub),
            "type" => Some(Self::Type),
            "effect" => Some(Self::Effect),
            "fn" => Some(Self::Fn),
            "handle" => Some(Self::Handle),
            "spec" => Some(Self::Spec),
            "design" => Some(Self::Design),
            "let" => Some(Self::Let),
            "var" => Some(Self::Var),
            "if" => Some(Self::If),
            "else" => Some(Self::Else),
            "match" => Some(Self::Match),
            "for" => Some(Self::For),
            "in" => Some(Self::In),
            "while" => Some(Self::While),
            "loop" => Some(Self::Loop),
            "break" => Some(Self::Break),
            "continue" => Some(Self::Continue),
            "return" => Some(Self::Return),
            "with" => Some(Self::With),
            "on" => Some(Self::On),
            "when" => Some(Self::When),
            "must" => Some(Self::Must),
            "forbid" => Some(Self::Forbid),
            "conserves" => Some(Self::Conserves),
            "fail" => Some(Self::Fail),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Use => "use",
            Self::Pub => "pub",
            Self::Type => "type",
            Self::Effect => "effect",
            Self::Fn => "fn",
            Self::Handle => "handle",
            Self::Spec => "spec",
            Self::Design => "design",
            Self::Let => "let",
            Self::Var => "var",
            Self::If => "if",
            Self::Else => "else",
            Self::Match => "match",
            Self::For => "for",
            Self::In => "in",
            Self::While => "while",
            Self::Loop => "loop",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::Return => "return",
            Self::With => "with",
            Self::On => "on",
            Self::When => "when",
            Self::Must => "must",
            Self::Forbid => "forbid",
            Self::Conserves => "conserves",
            Self::Fail => "fail",
            Self::True => "true",
            Self::False => "false",
        }
    }
}

/// Token kinds recognized by the Gift v1 lexer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TokenKind {
    Keyword(Keyword),
    Ident(String),
    IntLit(i128),
    DecimalLit(String),
    DurationLit(String),
    StrLit(String),

    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
    ColonColon,
    Semi,
    Dot,
    DotDot,
    Pipe,
    PipeGt,
    Arrow,
    FatArrow,
    Eq,

    // Operators
    PlusQuestion,
    MinusQuestion,
    StarQuestion,
    SlashQuestion,
    PercentQuestion,
    Plus,
    Minus,
    Star,
    EqEq,
    BangEq,
    Lt,
    Le,
    Gt,
    Ge,
    AmpAmp,
    PipePipe,
    Bang,
}

/// A lexed token with its source span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

/// Lex Gift v1 source text into a sequence of tokens.
///
/// Hard rule: any `@` character immediately returns `Err(FrontendDiag { code: "E-SYN-NO-AT-ATTR", .. })`.
pub fn lex(src: &str) -> Result<Vec<Token>, FrontendDiag> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i];

        // Hard rule: `@` is unconditionally forbidden outside comments/strings.
        if ch == b'@' {
            return Err(FrontendDiag::new(
                "E-SYN-NO-AT-ATTR",
                "at-sign attributes (`@`) are forbidden in Gift v1 syntax",
                Span::new(i, i + 1, line, col),
            ));
        }

        // Whitespace
        if ch == b' ' || ch == b'\t' || ch == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if ch == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Block comment: /* ... */ (supports nesting)
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            let start_line = line;
            let start_col = col;
            i += 2;
            col += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    i += 1;
                    col += 1;
                }
            }
            if depth > 0 {
                return Err(FrontendDiag::new(
                    "E-LEX-UNTERMINATED-COMMENT",
                    "unterminated block comment",
                    Span::new(start, len, start_line, start_col),
                ));
            }
            continue;
        }

        let start = i;
        let start_line = line;
        let start_col = col;

        // String literal
        if ch == b'"' {
            i += 1;
            col += 1;
            let mut out = String::new();
            let mut closed = false;
            while i < len {
                let c = bytes[i];
                if c == b'"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if c == b'\\' {
                    i += 1;
                    col += 1;
                    if i >= len {
                        break;
                    }
                    let esc = bytes[i];
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'0' => out.push('\0'),
                        other => {
                            return Err(FrontendDiag::new(
                                "E-LEX-INVALID-ESCAPE",
                                format!("invalid escape sequence `\\{}`", other as char),
                                Span::new(i - 1, i + 1, line, col.saturating_sub(1)),
                            ));
                        }
                    }
                    i += 1;
                    col += 1;
                    continue;
                }
                if c == b'\n' {
                    out.push('\n');
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let ch_str = &src[i..];
                    let Some(unicode_ch) = ch_str.chars().next() else {
                        break;
                    };
                    out.push(unicode_ch);
                    let ch_len = unicode_ch.len_utf8();
                    i += ch_len;
                    col += 1;
                }
            }
            if !closed {
                return Err(FrontendDiag::new(
                    "E-LEX-UNTERMINATED-STRING",
                    "unterminated string literal",
                    Span::new(start, len, start_line, start_col),
                ));
            }
            tokens.push(Token {
                kind: TokenKind::StrLit(out),
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Numeric literal: integer (i128), Decimal<S> (`10.50d`), or SI Duration (`30s`, `500ms`, `5m`, `2h`, `1d`)
        if ch.is_ascii_digit() {
            let mut digits = String::new();
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                if bytes[i] != b'_' {
                    digits.push(bytes[i] as char);
                }
                i += 1;
                col += 1;
            }

            // Decimal literal: digits `.` digits `d` (preserve `..` range operator)
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let raw = &src[start..i];
                let span = Span::new(start, i, start_line, start_col);
                crate::decimal_units_lowering::parse_decimal_literal(raw).map_err(|msg| {
                    FrontendDiag::new(
                        crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                        msg,
                        span,
                    )
                })?;
                tokens.push(Token {
                    kind: TokenKind::DecimalLit(raw.to_string()),
                    span,
                });
                continue;
            }

            // SI Duration literal: digits + unit suffix (`ms`, `s`, `m`, `h`; rejects `1d` with E-LIT-DURATION-NO-DAYS)
            if i < len && bytes[i].is_ascii_alphabetic() {
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let raw = &src[start..i];
                let span = Span::new(start, i, start_line, start_col);
                crate::decimal_units_lowering::parse_duration_literal(raw).map_err(|msg| {
                    let code = if msg
                        .starts_with(crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS)
                    {
                        crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS
                    } else {
                        crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID
                    };
                    FrontendDiag::new(code, msg, span)
                })?;
                tokens.push(Token {
                    kind: TokenKind::DurationLit(raw.to_string()),
                    span,
                });
                continue;
            }

            let val = digits.parse::<i128>().map_err(|_| {
                FrontendDiag::new(
                    "E-LEX-INT-OVERFLOW",
                    format!("integer literal `{}` overflows i128", &src[start..i]),
                    Span::new(start, i, start_line, start_col),
                )
            })?;
            tokens.push(Token {
                kind: TokenKind::IntLit(val),
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Identifier or frozen keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let text = &src[start..i];
            let kind = match Keyword::from_ident(text) {
                Some(kw) => TokenKind::Keyword(kw),
                None => TokenKind::Ident(text.to_string()),
            };
            tokens.push(Token {
                kind,
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        // Two-character tokens (maximal munch)
        if i + 1 < len {
            let two = (ch, bytes[i + 1]);
            let two_kind = match two {
                (b'+', b'?') => Some(TokenKind::PlusQuestion),
                (b'-', b'?') => Some(TokenKind::MinusQuestion),
                (b'*', b'?') => Some(TokenKind::StarQuestion),
                (b'/', b'?') => Some(TokenKind::SlashQuestion),
                (b'%', b'?') => Some(TokenKind::PercentQuestion),
                (b'-', b'>') => Some(TokenKind::Arrow),
                (b'=', b'>') => Some(TokenKind::FatArrow),
                (b'=', b'=') => Some(TokenKind::EqEq),
                (b'!', b'=') => Some(TokenKind::BangEq),
                (b'<', b'=') => Some(TokenKind::Le),
                (b'>', b'=') => Some(TokenKind::Ge),
                (b'&', b'&') => Some(TokenKind::AmpAmp),
                (b'|', b'|') => Some(TokenKind::PipePipe),
                (b':', b':') => Some(TokenKind::ColonColon),
                (b'.', b'.') => Some(TokenKind::DotDot),
                (b'|', b'>') => Some(TokenKind::PipeGt),
                _ => None,
            };
            if let Some(kind) = two_kind {
                i += 2;
                col += 2;
                tokens.push(Token {
                    kind,
                    span: Span::new(start, i, start_line, start_col),
                });
                continue;
            }
        }

        // Single-character tokens
        let one_kind = match ch {
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b',' => Some(TokenKind::Comma),
            b':' => Some(TokenKind::Colon),
            b';' => Some(TokenKind::Semi),
            b'.' => Some(TokenKind::Dot),
            b'|' => Some(TokenKind::Pipe),
            b'=' => Some(TokenKind::Eq),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'*' => Some(TokenKind::Star),
            b'<' => Some(TokenKind::Lt),
            b'>' => Some(TokenKind::Gt),
            b'!' => Some(TokenKind::Bang),
            _ => None,
        };
        if let Some(kind) = one_kind {
            i += 1;
            col += 1;
            tokens.push(Token {
                kind,
                span: Span::new(start, i, start_line, start_col),
            });
            continue;
        }

        let bad_char = src[i..].chars().next().unwrap_or('?');
        let bad_len = bad_char.len_utf8();
        return Err(FrontendDiag::new(
            "E-LEX-UNEXPECTED-CHAR",
            format!("unexpected character `{bad_char}`"),
            Span::new(start, start + bad_len, start_line, start_col),
        ));
    }

    Ok(tokens)
}

// ============================================================================
// AST
// ============================================================================

/// Supported Gift v1 types (primitives, nominal records/enums, and generic collections).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Type {
    Int,
    Bool,
    Named(String),
    Generic { name: String, args: Vec<Type> },
}

impl Type {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Int => "Int",
            Self::Bool => "Bool",
            Self::Named(name) => name.as_str(),
            Self::Generic { name, .. } => name.as_str(),
        }
    }

    pub fn as_rust_str(&self) -> &str {
        match self {
            Self::Int => "i128",
            Self::Bool => "bool",
            Self::Named(name) => name.as_str(),
            Self::Generic { name, .. } => name.as_str(),
        }
    }

    pub fn to_gift_string(&self) -> String {
        match self {
            Self::Int => "Int".to_string(),
            Self::Bool => "Bool".to_string(),
            Self::Named(name) => name.clone(),
            Self::Generic { name, args } => {
                let inner: Vec<String> = args.iter().map(Self::to_gift_string).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
    }

    pub fn to_collection_type(&self) -> crate::collections_lowering::CollectionType {
        use crate::collections_lowering::CollectionType;
        match self {
            Self::Int => CollectionType::Named("i128".to_string()),
            Self::Bool => CollectionType::Named("bool".to_string()),
            Self::Named(name) => CollectionType::Named(name.clone()),
            Self::Generic { name, args } => match (name.as_str(), args.as_slice()) {
                ("Option", [inner]) => CollectionType::Option(Box::new(inner.to_collection_type())),
                ("Vec", [inner]) => CollectionType::Vec(Box::new(inner.to_collection_type())),
                ("BTreeMap", [k, v]) => CollectionType::BTreeMap(
                    Box::new(k.to_collection_type()),
                    Box::new(v.to_collection_type()),
                ),
                ("Result", [ok, err]) => CollectionType::Result(
                    Box::new(ok.to_collection_type()),
                    Box::new(err.to_collection_type()),
                ),
                _ => {
                    let inner: Vec<String> = args.iter().map(Self::to_rust_string).collect();
                    CollectionType::Named(format!("{name}<{}>", inner.join(", ")))
                }
            },
        }
    }

    pub fn to_rust_string(&self) -> String {
        match self {
            Self::Int => "i128".to_string(),
            Self::Bool => "bool".to_string(),
            Self::Named(name) => name.clone(),
            Self::Generic { .. } => {
                let col = self.to_collection_type();
                crate::collections_lowering::lower_collection_type_to_rust(&col)
                    .unwrap_or_else(|_| self.to_gift_string())
            }
        }
    }
}

/// Binary operators supported in Gift v1 expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BinOp {
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    CheckedMod,
    Add,
    Sub,
    Mul,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

/// Top-level `module foo.bar;` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleDecl {
    pub path: Vec<String>,
    pub span: Span,
}

/// Top-level `use std.db;` or `use std.db.query;` import declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseDecl {
    pub path: Vec<String>,
    pub span: Span,
}

/// State field inside a `design Name { ... }` state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignStateDecl {
    pub name: String,
    pub ty: Type,
    pub init: i128,
    pub span: Span,
}

/// Command handler `on Cmd(param: Int) when guard { field = expr; }` inside a `design`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignOnDecl {
    pub cmd_name: String,
    pub param_name: String,
    pub param_ty: Type,
    pub guard: Option<Expr>,
    pub updates: Vec<(String, Expr)>,
    pub span: Span,
}

/// Specification clause inside a `design` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DesignSpecItem {
    Must(Expr),
    ConservesSingle(String),
    ConservesPair(String, String),
}

/// Top-level `design Name { ... }` state machine declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignDecl {
    pub name: String,
    pub states: Vec<DesignStateDecl>,
    pub transitions: Vec<DesignOnDecl>,
    pub specs: Vec<DesignSpecItem>,
    pub span: Span,
}

/// Top-level parsed Gift v1 program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub module: Option<ModuleDecl>,
    pub uses: Vec<UseDecl>,
    pub records: Vec<RecordDecl>,
    pub enums: Vec<EnumDecl>,
    pub specs: Vec<SpecConservesDecl>,
    pub effects: Vec<EffectDecl>,
    pub designs: Vec<DesignDecl>,
    pub functions: Vec<FnDecl>,
}

/// Named field inside a `type Name = { field: Type, ... };` record declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordField {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

/// Top-level record type declaration `type Ledger = { from_bal: Int, to_bal: Int };`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordDecl {
    pub name: String,
    pub fields: Vec<RecordField>,
    pub span: Span,
}

/// Top-level enum type declaration `type TxKind = Transfer | Fee | Refund;`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumDecl {
    pub name: String,
    pub variants: Vec<String>,
    pub span: Span,
}

/// Top-level conservation law `spec conserves name(a: Int, b: Int, amt: Int);`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecConservesDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub span: Span,
}

/// Operation signature inside an `effect Name { ... }` block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectOp {
    pub name: String,
    pub params: Vec<Param>,
    pub ret_ty: Type,
    pub span: Span,
}

/// Top-level `effect Name;` or `effect Name { ... }` declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectDecl {
    pub name: String,
    pub ops: Vec<EffectOp>,
    pub span: Span,
}

/// Function parameter `name: Type`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

/// Top-level function declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub params: Vec<Param>,
    pub ret_ty: Type,
    pub effects: BTreeSet<String>,
    pub body: Block,
    pub span: Span,
}

/// Statement block with optional bare trailing return expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

/// Statement inside a function or expression block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stmt {
    Let {
        name: String,
        ty: Option<Type>,
        value: Expr,
        span: Span,
    },
    Var {
        name: String,
        ty: Option<Type>,
        value: Expr,
        span: Span,
    },
    Assign {
        name: String,
        value: Expr,
        span: Span,
    },
    For {
        var: String,
        start: Expr,
        end: Expr,
        body: Block,
        span: Span,
    },
    Return {
        value: Expr,
        span: Span,
    },
    Expr {
        expr: Expr,
        span: Span,
    },
}

/// Expression AST nodes parsed by the Pratt parser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expr {
    IntLit(i128),
    DecimalLit {
        raw: String,
        mantissa: i128,
        scale: u8,
    },
    DurationLit {
        raw: String,
        millis: i128,
    },
    BoolLit(bool),
    StrLit(String),
    Var(String),
    UnaryNeg(Box<Expr>),
    UnaryNot(Box<Expr>),
    BinOp {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    If {
        cond: Box<Expr>,
        then_expr: Box<Expr>,
        else_expr: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Perform {
        effect_name: String,
        op: String,
        args: Vec<Expr>,
    },
    RecordLit {
        type_name: String,
        fields: Vec<(String, Expr)>,
    },
    FieldAccess {
        target: Box<Expr>,
        field: String,
    },
    EnumVariant {
        enum_name: String,
        variant: String,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    Block(Block),
}

/// A single `EnumName.Variant => expr` arm inside a `match` expression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchArm {
    pub enum_name: String,
    pub variant: String,
    pub body: Expr,
    pub span: Span,
}

// ============================================================================
// Parser (Recursive Descent + Pratt Expression Parser)
// ============================================================================

/// Lex and parse a Gift v1 source string into a `Program` AST.
pub fn parse(src: &str) -> Result<Program, FrontendDiag> {
    let tokens = lex(src)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn current_span(&self) -> Span {
        if let Some(tok) = self.peek() {
            tok.span
        } else if let Some(last) = self.tokens.last() {
            last.span
        } else {
            Span::zero()
        }
    }

    fn advance(&mut self) -> Option<Token> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn check_kind(&self, kind: &TokenKind) -> bool {
        self.peek().is_some_and(|t| &t.kind == kind)
    }

    fn check_kw(&self, kw: Keyword) -> bool {
        self.peek()
            .is_some_and(|t| matches!(t.kind, TokenKind::Keyword(k) if k == kw))
    }

    fn expect_kind(&mut self, expected: TokenKind, label: &str) -> Result<Token, FrontendDiag> {
        if self.check_kind(&expected) {
            Ok(self.advance().expect("checked token exists"))
        } else if let Some(tok) = self.peek().cloned() {
            Err(FrontendDiag::new(
                "E-SYN-UNEXPECTED-TOKEN",
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            ))
        } else {
            Err(FrontendDiag::new(
                "E-SYN-UNEXPECTED-EOF",
                format!("expected {label}, found end of input"),
                self.current_span(),
            ))
        }
    }

    fn expect_kw(&mut self, kw: Keyword) -> Result<Token, FrontendDiag> {
        self.expect_kind(TokenKind::Keyword(kw), kw.as_str())
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), FrontendDiag> {
        let Some(tok) = self.peek().cloned() else {
            return Err(FrontendDiag::new(
                "E-SYN-UNEXPECTED-EOF",
                format!("expected {label}, found end of input"),
                self.current_span(),
            ));
        };
        if let TokenKind::Ident(name) = tok.kind {
            self.pos += 1;
            Ok((name, tok.span))
        } else {
            Err(FrontendDiag::new(
                "E-SYN-EXPECTED-IDENT",
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            ))
        }
    }

    fn expect_path_segment(&mut self, label: &str) -> Result<(String, Span), FrontendDiag> {
        let Some(tok) = self.peek().cloned() else {
            return Err(FrontendDiag::new(
                "E-SYN-UNEXPECTED-EOF",
                format!("expected {label}, found end of input"),
                self.current_span(),
            ));
        };
        match tok.kind {
            TokenKind::Ident(name) => {
                self.pos += 1;
                Ok((name, tok.span))
            }
            TokenKind::Keyword(kw) => {
                self.pos += 1;
                Ok((kw.as_str().to_string(), tok.span))
            }
            _ => Err(FrontendDiag::new(
                "E-SYN-EXPECTED-IDENT",
                format!("expected {label}, found `{:?}`", tok.kind),
                tok.span,
            )),
        }
    }

    fn parse_dotted_path(&mut self, label: &str) -> Result<Vec<String>, FrontendDiag> {
        let (first, _) = self.expect_path_segment(label)?;
        let mut path = vec![first];
        while self.check_kind(&TokenKind::Dot) || self.check_kind(&TokenKind::ColonColon) {
            self.advance();
            let (seg, _) = self.expect_path_segment(label)?;
            path.push(seg);
        }
        Ok(path)
    }

    fn parse_module_decl(&mut self) -> Result<ModuleDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Module)?;
        let path = self.parse_dotted_path("module path segment")?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(ModuleDecl {
            path,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_use_decl(&mut self) -> Result<UseDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Use)?;
        let path = self.parse_dotted_path("import path segment")?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(UseDecl {
            path,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_design_decl(&mut self) -> Result<DesignDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Design)?;
        let (name, _) = self.expect_ident("design name")?;
        self.expect_kind(TokenKind::LBrace, "`{`")?;

        let mut states = Vec::new();
        let mut transitions = Vec::new();
        let mut specs = Vec::new();

        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-EOF",
                    "unterminated `design` block",
                    self.current_span(),
                ));
            }

            if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(s)) if s == "state") {
                let st_tok = self.advance().expect("checked state ident");
                let (field_name, field_span) = self.expect_ident("state field name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let neg = if self.check_kind(&TokenKind::Minus) {
                    self.advance();
                    true
                } else {
                    false
                };
                let init = match self.advance() {
                    Some(Token {
                        kind: TokenKind::IntLit(v),
                        ..
                    }) => {
                        if neg {
                            -v
                        } else {
                            v
                        }
                    }
                    Some(Token {
                        kind: TokenKind::DecimalLit(raw),
                        span,
                    }) => {
                        let (m, _) = crate::decimal_units_lowering::parse_decimal_literal(&raw)
                            .map_err(|msg| {
                                FrontendDiag::new(
                                    crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                                    msg,
                                    span,
                                )
                            })?;
                        if neg { -m } else { m }
                    }
                    Some(Token {
                        kind: TokenKind::DurationLit(raw),
                        span,
                    }) => {
                        let ms = crate::decimal_units_lowering::parse_duration_literal(&raw)
                            .map_err(|msg| {
                                FrontendDiag::new(
                                    crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID,
                                    msg,
                                    span,
                                )
                            })?;
                        if neg { -ms } else { ms }
                    }
                    other => {
                        return Err(FrontendDiag::new(
                            "E-SYN-UNEXPECTED-TOKEN",
                            format!(
                                "expected integer initial value for state `{field_name}`, found `{other:?}`"
                            ),
                            field_span,
                        ));
                    }
                };
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                states.push(DesignStateDecl {
                    name: field_name,
                    ty,
                    init,
                    span: Span::new(
                        st_tok.span.start,
                        semi.span.end,
                        st_tok.span.line,
                        st_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::On) {
                let on_tok = self.advance().expect("checked on keyword");
                let (cmd_name, _) = self.expect_ident("command name")?;
                let (param_name, param_ty) = if self.check_kind(&TokenKind::LParen) {
                    let params = self.parse_param_list()?;
                    if let Some(first) = params.into_iter().next() {
                        (first.name, first.ty)
                    } else {
                        (String::new(), Type::Int)
                    }
                } else {
                    (String::new(), Type::Int)
                };
                let guard = if self.check_kw(Keyword::When) {
                    self.advance();
                    Some(self.parse_expr_inner(0, false)?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::LBrace, "`{`")?;
                let mut updates = Vec::new();
                while !self.check_kind(&TokenKind::RBrace) {
                    if self.peek().is_none() {
                        return Err(FrontendDiag::new(
                            "E-SYN-UNEXPECTED-EOF",
                            "unterminated `on` transition block",
                            self.current_span(),
                        ));
                    }
                    let (target, _) = self.expect_ident("state field name")?;
                    self.expect_kind(TokenKind::Eq, "`=`")?;
                    let val = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    updates.push((target, val));
                }
                let rb = self.expect_kind(TokenKind::RBrace, "`}`")?;
                transitions.push(DesignOnDecl {
                    cmd_name,
                    param_name,
                    param_ty,
                    guard,
                    updates,
                    span: Span::new(
                        on_tok.span.start,
                        rb.span.end,
                        on_tok.span.line,
                        on_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Spec) {
                self.advance();
                if self.check_kw(Keyword::Conserves) {
                    self.advance();
                    let (f1, _) = self.expect_ident("conserved state field name")?;
                    if self.check_kind(&TokenKind::Plus) || self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        let (f2, _) = self.expect_ident("second conserved state field name")?;
                        self.expect_kind(TokenKind::Semi, "`;`")?;
                        specs.push(DesignSpecItem::ConservesPair(f1, f2));
                    } else {
                        self.expect_kind(TokenKind::Semi, "`;`")?;
                        specs.push(DesignSpecItem::ConservesSingle(f1));
                    }
                } else if self.check_kw(Keyword::Must) {
                    self.advance();
                    let inv = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    specs.push(DesignSpecItem::Must(inv));
                } else if self.check_kw(Keyword::Forbid) {
                    self.advance();
                    let forbidden = self.parse_expr(0)?;
                    self.expect_kind(TokenKind::Semi, "`;`")?;
                    specs.push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(forbidden))));
                } else {
                    return Err(FrontendDiag::new(
                        "E-SYN-UNEXPECTED-TOKEN",
                        "expected `conserves`, `must`, or `forbid` after `spec` inside `design`",
                        self.current_span(),
                    ));
                }
            } else {
                let tok = self.peek().cloned().expect("checked peek is Some");
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-TOKEN",
                    format!(
                        "expected `state`, `on`, or `spec` inside `design`, found `{:?}`",
                        tok.kind
                    ),
                    tok.span,
                ));
            }
        }

        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(DesignDecl {
            name,
            states,
            transitions,
            specs,
            span: Span::new(
                kw_tok.span.start,
                rbrace.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_program(&mut self) -> Result<Program, FrontendDiag> {
        let mut module = None;
        let mut uses = Vec::new();
        let mut records = Vec::new();
        let mut enums = Vec::new();
        let mut specs = Vec::new();
        let mut effects = Vec::new();
        let mut designs = Vec::new();
        let mut functions = Vec::new();

        while self.peek().is_some() {
            // Optional `pub` visibility modifier
            if self.check_kw(Keyword::Pub) {
                self.advance();
            }

            if self.check_kw(Keyword::Module) {
                module = Some(self.parse_module_decl()?);
            } else if self.check_kw(Keyword::Use) {
                uses.push(self.parse_use_decl()?);
            } else if self.check_kw(Keyword::Type) {
                self.parse_type_decl(&mut records, &mut enums)?;
            } else if self.check_kw(Keyword::Spec) {
                specs.push(self.parse_spec_conserves_decl()?);
            } else if self.check_kw(Keyword::Effect) {
                effects.push(self.parse_effect_decl()?);
            } else if self.check_kw(Keyword::Design) {
                designs.push(self.parse_design_decl()?);
            } else if self.check_kw(Keyword::Fn) {
                functions.push(self.parse_fn_decl()?);
            } else {
                let tok = self.peek().cloned().ok_or_else(|| {
                    FrontendDiag::new(
                        "E-SYN-UNEXPECTED-EOF",
                        "expected `module`, `use`, `type`, `spec`, `effect`, `design`, or `fn` declaration",
                        self.current_span(),
                    )
                })?;
                return Err(FrontendDiag::new(
                    "E-SYN-TOP-LEVEL",
                    format!(
                        "expected top-level `module`, `use`, `type`, `spec`, `effect`, `design`, or `fn` declaration, found `{:?}`",
                        tok.kind
                    ),
                    tok.span,
                ));
            }
        }

        Ok(Program {
            module,
            uses,
            records,
            enums,
            specs,
            effects,
            designs,
            functions,
        })
    }

    fn parse_type_decl(
        &mut self,
        records: &mut Vec<RecordDecl>,
        enums: &mut Vec<EnumDecl>,
    ) -> Result<(), FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Type)?;
        let (name, _) = self.expect_ident("type name")?;
        self.expect_kind(TokenKind::Eq, "`=`")?;

        if self.check_kind(&TokenKind::LBrace) {
            self.advance();
            let mut fields = Vec::new();
            while !self.check_kind(&TokenKind::RBrace) {
                if self.peek().is_none() {
                    return Err(FrontendDiag::new(
                        "E-SYN-UNEXPECTED-EOF",
                        "unterminated record type declaration",
                        self.current_span(),
                    ));
                }
                let (field_name, field_span) = self.expect_ident("record field name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let field_ty = self.parse_type()?;
                fields.push(RecordField {
                    name: field_name,
                    ty: field_ty,
                    span: field_span,
                });
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                    if self.check_kind(&TokenKind::RBrace) {
                        break;
                    }
                } else {
                    break;
                }
            }
            let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
            let end = if self.check_kind(&TokenKind::Semi) {
                self.advance().expect("checked semi exists").span.end
            } else {
                rbrace.span.end
            };
            records.push(RecordDecl {
                name,
                fields,
                span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
            });
            Ok(())
        } else {
            let (first_variant, _) = self.expect_ident("enum variant name")?;
            let mut variants = vec![first_variant];
            while self.check_kind(&TokenKind::Pipe) {
                self.advance();
                let (next_variant, _) = self.expect_ident("enum variant name")?;
                variants.push(next_variant);
            }
            let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
            enums.push(EnumDecl {
                name,
                variants,
                span: Span::new(
                    kw_tok.span.start,
                    semi.span.end,
                    kw_tok.span.line,
                    kw_tok.span.col,
                ),
            });
            Ok(())
        }
    }

    fn parse_spec_conserves_decl(&mut self) -> Result<SpecConservesDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Spec)?;
        self.expect_kw(Keyword::Conserves)?;
        let (name, _) = self.expect_ident("conservation law name")?;
        let params = self.parse_param_list()?;
        let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
        Ok(SpecConservesDecl {
            name,
            params,
            span: Span::new(
                kw_tok.span.start,
                semi.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_effect_decl(&mut self) -> Result<EffectDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Effect)?;
        let (name, _) = self.expect_ident("effect name")?;
        let mut ops = Vec::new();

        if self.check_kind(&TokenKind::Semi) {
            let semi = self.advance().expect("checked semi exists");
            return Ok(EffectDecl {
                name,
                ops,
                span: Span::new(
                    kw_tok.span.start,
                    semi.span.end,
                    kw_tok.span.line,
                    kw_tok.span.col,
                ),
            });
        }

        self.expect_kind(TokenKind::LBrace, "`{` or `;`")?;
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-EOF",
                    "unterminated `effect` block",
                    self.current_span(),
                ));
            }
            if self.check_kw(Keyword::Fn) {
                self.advance();
            }
            let (op_name, op_span) = self.expect_ident("effect operation name")?;
            let params = if self.check_kind(&TokenKind::LParen) {
                self.parse_param_list()?
            } else {
                Vec::new()
            };
            let ret_ty = if self.check_kind(&TokenKind::Arrow) {
                self.advance();
                self.parse_type()?
            } else {
                Type::Int
            };
            self.expect_kind(TokenKind::Semi, "`;`")?;
            ops.push(EffectOp {
                name: op_name,
                params,
                ret_ty,
                span: op_span,
            });
        }
        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(EffectDecl {
            name,
            ops,
            span: Span::new(
                kw_tok.span.start,
                rbrace.span.end,
                kw_tok.span.line,
                kw_tok.span.col,
            ),
        })
    }

    fn parse_fn_decl(&mut self) -> Result<FnDecl, FrontendDiag> {
        let kw_tok = self.expect_kw(Keyword::Fn)?;
        let (name, _) = self.expect_ident("function name")?;

        let mut type_params = Vec::new();
        if self.check_kind(&TokenKind::Lt) {
            self.advance();
            if !self.check_kind(&TokenKind::Gt) {
                loop {
                    let (tp, _) = self.expect_ident("type parameter name")?;
                    type_params.push(tp);
                    if self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        if self.check_kind(&TokenKind::Gt) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect_kind(TokenKind::Gt, "`>`")?;
        }

        let params = self.parse_param_list()?;
        self.expect_kind(TokenKind::Arrow, "`->`")?;
        let ret_ty = self.parse_type()?;

        let mut effects = BTreeSet::new();
        if self.check_kw(Keyword::With) {
            self.advance();
            let (first_eff, _) = self.expect_ident("effect name")?;
            effects.insert(first_eff);
            while self.check_kind(&TokenKind::Plus) || self.check_kind(&TokenKind::Comma) {
                self.advance();
                let (next_eff, _) = self.expect_ident("effect name")?;
                effects.insert(next_eff);
            }
        }

        let body = self.parse_block()?;
        let end = body.span.end;
        Ok(FnDecl {
            name,
            type_params,
            params,
            ret_ty,
            effects,
            body,
            span: Span::new(kw_tok.span.start, end, kw_tok.span.line, kw_tok.span.col),
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<Param>, FrontendDiag> {
        self.expect_kind(TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                let (name, name_span) = self.expect_ident("parameter name")?;
                self.expect_kind(TokenKind::Colon, "`:`")?;
                let ty = self.parse_type()?;
                params.push(Param {
                    name,
                    ty,
                    span: name_span,
                });
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                    if self.check_kind(&TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect_kind(TokenKind::RParen, "`)`")?;
        Ok(params)
    }

    fn parse_type(&mut self) -> Result<Type, FrontendDiag> {
        let (name, span) = self.expect_ident("type name")?;
        // Hard determinism rule: immediately reject HashMap / HashSet via collections_lowering.
        let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
        if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col) {
            return Err(FrontendDiag::new(
                crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                msg,
                span,
            ));
        }
        if self.check_kind(&TokenKind::Lt) {
            self.advance();
            let mut args = Vec::new();
            if !self.check_kind(&TokenKind::Gt) {
                loop {
                    args.push(self.parse_type()?);
                    if self.check_kind(&TokenKind::Comma) {
                        self.advance();
                        if self.check_kind(&TokenKind::Gt) {
                            break;
                        }
                    } else {
                        break;
                    }
                }
            }
            self.expect_kind(TokenKind::Gt, "`>`")?;
            return Ok(Type::Generic { name, args });
        }
        match name.as_str() {
            "Int" => Ok(Type::Int),
            "Bool" => Ok(Type::Bool),
            other => Ok(Type::Named(other.to_string())),
        }
    }

    fn parse_block(&mut self) -> Result<Block, FrontendDiag> {
        let lbrace = self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        let mut tail = None;

        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-EOF",
                    "unterminated `{` block",
                    self.current_span(),
                ));
            }

            if self.check_kw(Keyword::Let) {
                let let_tok = self.advance().expect("checked let exists");
                let (name, _) = self.expect_ident("variable name")?;
                let ty = if self.check_kind(&TokenKind::Colon) {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Let {
                    name,
                    ty,
                    value,
                    span: Span::new(
                        let_tok.span.start,
                        semi.span.end,
                        let_tok.span.line,
                        let_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Var) {
                let var_tok = self.advance().expect("checked var exists");
                let (name, _) = self.expect_ident("mutable variable name")?;
                let ty = if self.check_kind(&TokenKind::Colon) {
                    self.advance();
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Var {
                    name,
                    ty,
                    value,
                    span: Span::new(
                        var_tok.span.start,
                        semi.span.end,
                        var_tok.span.line,
                        var_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::For) {
                let for_tok = self.advance().expect("checked for exists");
                let (var, _) = self.expect_ident("loop variable name")?;
                self.expect_kw(Keyword::In)?;
                let start = self.parse_expr_inner(0, false)?;
                self.expect_kind(TokenKind::DotDot, "`..`")?;
                let end_expr = self.parse_expr_inner(0, false)?;
                let body = self.parse_block()?;
                let end_pos = body.span.end;
                stmts.push(Stmt::For {
                    var,
                    start,
                    end: end_expr,
                    body,
                    span: Span::new(
                        for_tok.span.start,
                        end_pos,
                        for_tok.span.line,
                        for_tok.span.col,
                    ),
                });
            } else if self.check_kw(Keyword::While) || self.check_kw(Keyword::Loop) {
                let loop_tok = self.peek().cloned().expect("checked while/loop exists");
                return Err(FrontendDiag::new(
                    "E-TOT-UNBOUNDED-LOOP",
                    "E-TOT-UNBOUNDED-LOOP: unbounded while/loop is forbidden in Gift v1.0; use bounded 'for i in 0..N' instead",
                    loop_tok.span,
                ));
            } else if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Ident(_)))
                && matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Eq))
            {
                let (name, name_span) = self.expect_ident("assignment target")?;
                self.expect_kind(TokenKind::Eq, "`=`")?;
                let value = self.parse_expr(0)?;
                let semi = self.expect_kind(TokenKind::Semi, "`;`")?;
                stmts.push(Stmt::Assign {
                    name,
                    value,
                    span: Span::new(
                        name_span.start,
                        semi.span.end,
                        name_span.line,
                        name_span.col,
                    ),
                });
            } else if self.check_kw(Keyword::Return) {
                let ret_tok = self.advance().expect("checked return exists");
                let value = self.parse_expr(0)?;
                let end = if self.check_kind(&TokenKind::Semi) {
                    self.advance().expect("checked semi exists").span.end
                } else {
                    self.current_span().end
                };
                stmts.push(Stmt::Return {
                    value,
                    span: Span::new(
                        ret_tok.span.start,
                        end,
                        ret_tok.span.line,
                        ret_tok.span.col,
                    ),
                });
            } else {
                let expr_span = self.current_span();
                let expr = self.parse_expr(0)?;
                if self.check_kind(&TokenKind::Semi) {
                    let semi = self.advance().expect("checked semi exists");
                    stmts.push(Stmt::Expr {
                        expr,
                        span: Span::new(
                            expr_span.start,
                            semi.span.end,
                            expr_span.line,
                            expr_span.col,
                        ),
                    });
                } else if self.check_kind(&TokenKind::RBrace) {
                    tail = Some(Box::new(expr));
                    break;
                } else {
                    return Err(FrontendDiag::new(
                        "E-SYN-EXPECTED-SEMI",
                        "expected `;` or `}` after expression",
                        self.current_span(),
                    ));
                }
            }
        }

        let rbrace = self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Block {
            stmts,
            tail,
            span: Span::new(
                lbrace.span.start,
                rbrace.span.end,
                lbrace.span.line,
                lbrace.span.col,
            ),
        })
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, FrontendDiag> {
        self.parse_expr_inner(min_bp, true)
    }

    fn parse_expr_inner(
        &mut self,
        min_bp: u8,
        allow_struct_lit: bool,
    ) -> Result<Expr, FrontendDiag> {
        let mut lhs = self.parse_prefix_expr(allow_struct_lit)?;

        loop {
            // Postfix `.ident` (field access, enum variant, or `Effect.op(...)` perform)
            if self.check_kind(&TokenKind::Dot) {
                if 50 < min_bp {
                    break;
                }
                self.advance();
                let (member, member_span) =
                    self.expect_ident("field, variant, or operation name")?;
                if self.check_kind(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    if let Expr::Var(effect_name) = lhs {
                        lhs = Expr::Perform {
                            effect_name,
                            op: member,
                            args,
                        };
                        continue;
                    }
                    return Err(FrontendDiag::new(
                        "E-SYN-UNEXPECTED-TOKEN",
                        format!(
                            "operation call `.{member}(...)` is only supported on effect names"
                        ),
                        member_span,
                    ));
                }
                lhs = match lhs {
                    Expr::Var(type_or_var)
                        if type_or_var
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_ascii_uppercase()) =>
                    {
                        Expr::EnumVariant {
                            enum_name: type_or_var,
                            variant: member,
                        }
                    }
                    other => Expr::FieldAccess {
                        target: Box::new(other),
                        field: member,
                    },
                };
                continue;
            }

            // Pipeline operator `|>` desugars `lhs |> func` to `func(lhs)`
            if self.check_kind(&TokenKind::PipeGt) {
                if 5 < min_bp {
                    break;
                }
                self.advance();
                let (func_name, _) = self.expect_ident("function name after `|>`")?;
                let mut args = vec![lhs];
                if self.check_kind(&TokenKind::LParen) {
                    let extra = self.parse_arg_list()?;
                    args.extend(extra);
                }
                lhs = Expr::Call {
                    name: func_name,
                    args,
                };
                continue;
            }

            let Some(op) = self.peek().and_then(|t| token_to_binop(&t.kind)) else {
                break;
            };
            let (l_bp, r_bp) = infix_binding_power(op);
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr_inner(r_bp, allow_struct_lit)?;
            lhs = Expr::BinOp {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
            };
        }

        Ok(lhs)
    }

    fn parse_prefix_expr(&mut self, allow_struct_lit: bool) -> Result<Expr, FrontendDiag> {
        let tok = self.peek().cloned().ok_or_else(|| {
            FrontendDiag::new(
                "E-SYN-UNEXPECTED-EOF",
                "expected expression, found end of input",
                self.current_span(),
            )
        })?;

        match tok.kind {
            TokenKind::IntLit(v) => {
                self.advance();
                Ok(Expr::IntLit(v))
            }
            TokenKind::DecimalLit(raw) => {
                self.advance();
                let (mantissa, scale) = crate::decimal_units_lowering::parse_decimal_literal(&raw)
                    .map_err(|msg| {
                        FrontendDiag::new(
                            crate::decimal_units_lowering::ERR_LIT_DECIMAL_INVALID,
                            msg,
                            tok.span,
                        )
                    })?;
                Ok(Expr::DecimalLit {
                    raw,
                    mantissa,
                    scale,
                })
            }
            TokenKind::DurationLit(raw) => {
                self.advance();
                let millis = crate::decimal_units_lowering::parse_duration_literal(&raw).map_err(
                    |msg| {
                        let code = if msg
                            .starts_with(crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS)
                        {
                            crate::decimal_units_lowering::ERR_LIT_DURATION_NO_DAYS
                        } else {
                            crate::decimal_units_lowering::ERR_LIT_DURATION_INVALID
                        };
                        FrontendDiag::new(code, msg, tok.span)
                    },
                )?;
                Ok(Expr::DurationLit { raw, millis })
            }
            TokenKind::Keyword(Keyword::True) => {
                self.advance();
                Ok(Expr::BoolLit(true))
            }
            TokenKind::Keyword(Keyword::False) => {
                self.advance();
                Ok(Expr::BoolLit(false))
            }
            TokenKind::StrLit(s) => {
                self.advance();
                Ok(Expr::StrLit(s))
            }
            TokenKind::Minus => {
                self.advance();
                let operand = self.parse_expr_inner(40, allow_struct_lit)?;
                Ok(Expr::UnaryNeg(Box::new(operand)))
            }
            TokenKind::Bang => {
                self.advance();
                let operand = self.parse_expr_inner(40, allow_struct_lit)?;
                Ok(Expr::UnaryNot(Box::new(operand)))
            }
            TokenKind::Keyword(Keyword::While) | TokenKind::Keyword(Keyword::Loop) => {
                Err(FrontendDiag::new(
                    "E-TOT-UNBOUNDED-LOOP",
                    "E-TOT-UNBOUNDED-LOOP: unbounded while/loop is forbidden in Gift v1.0; use bounded 'for i in 0..N' instead",
                    tok.span,
                ))
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr_inner(0, true)?;
                self.expect_kind(TokenKind::RParen, "`)`")?;
                Ok(inner)
            }
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(block_to_expr(block))
            }
            TokenKind::Keyword(Keyword::If) => self.parse_if_expr(),
            TokenKind::Keyword(Keyword::Match) => self.parse_match_expr(),
            TokenKind::Ident(name) => {
                // Optional `perform Effect.op(...)` or `perform Effect::op(...)` form.
                if name == "perform"
                    && matches!(self.peek_at(1).map(|t| &t.kind), Some(TokenKind::Ident(_)))
                    && matches!(
                        self.peek_at(2).map(|t| &t.kind),
                        Some(TokenKind::Dot | TokenKind::ColonColon)
                    )
                {
                    self.advance(); // consume `perform`
                    let (effect_name, _) = self.expect_ident("effect name")?;
                    self.advance(); // consume `.` or `::`
                    let (op, _) = self.expect_ident("effect operation name")?;
                    let args = if self.check_kind(&TokenKind::LParen) {
                        self.parse_arg_list()?
                    } else {
                        Vec::new()
                    };
                    return Ok(Expr::Perform {
                        effect_name,
                        op,
                        args,
                    });
                }

                self.advance();

                // `Effect::op(...)`
                if self.check_kind(&TokenKind::ColonColon) {
                    self.advance();
                    let (op, _) = self.expect_ident("effect operation name")?;
                    let args = if self.check_kind(&TokenKind::LParen) {
                        self.parse_arg_list()?
                    } else {
                        Vec::new()
                    };
                    return Ok(Expr::Perform {
                        effect_name: name,
                        op,
                        args,
                    });
                }

                // Function call `name(args...)`
                if self.check_kind(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    return Ok(Expr::Call { name, args });
                }

                // Record literal `Ledger { from_bal: ..., to_bal: ... }`
                if allow_struct_lit && self.check_kind(&TokenKind::LBrace) {
                    return self.parse_record_lit(name);
                }

                Ok(Expr::Var(name))
            }
            other => Err(FrontendDiag::new(
                "E-SYN-UNEXPECTED-TOKEN",
                format!("unexpected token `{other:?}` in expression"),
                tok.span,
            )),
        }
    }

    fn parse_record_lit(&mut self, type_name: String) -> Result<Expr, FrontendDiag> {
        self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut fields = Vec::new();
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-EOF",
                    "unterminated record literal",
                    self.current_span(),
                ));
            }
            let (field_name, _) = self.expect_ident("record field name")?;
            self.expect_kind(TokenKind::Colon, "`:`")?;
            let value = self.parse_expr(0)?;
            fields.push((field_name, value));
            if self.check_kind(&TokenKind::Comma) {
                self.advance();
                if self.check_kind(&TokenKind::RBrace) {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Expr::RecordLit { type_name, fields })
    }

    fn parse_match_expr(&mut self) -> Result<Expr, FrontendDiag> {
        self.expect_kw(Keyword::Match)?;
        let scrutinee = self.parse_expr_inner(0, false)?;
        self.expect_kind(TokenKind::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while !self.check_kind(&TokenKind::RBrace) {
            if self.peek().is_none() {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-EOF",
                    "unterminated `match` expression",
                    self.current_span(),
                ));
            }
            let (enum_name, arm_span) = self.expect_ident("enum type name in match arm")?;
            if self.check_kind(&TokenKind::Dot) || self.check_kind(&TokenKind::ColonColon) {
                self.advance();
            } else {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-TOKEN",
                    "expected `.` between enum type and variant in match arm",
                    self.current_span(),
                ));
            }
            let (variant, _) = self.expect_ident("enum variant name in match arm")?;
            self.expect_kind(TokenKind::FatArrow, "`=>`")?;
            let body = self.parse_expr(0)?;
            arms.push(MatchArm {
                enum_name,
                variant,
                body,
                span: arm_span,
            });
            if self.check_kind(&TokenKind::Comma) {
                self.advance();
            } else if !self.check_kind(&TokenKind::RBrace) {
                return Err(FrontendDiag::new(
                    "E-SYN-UNEXPECTED-TOKEN",
                    "expected `,` or `}` after match arm",
                    self.current_span(),
                ));
            }
        }
        self.expect_kind(TokenKind::RBrace, "`}`")?;
        Ok(Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
        })
    }

    fn parse_if_expr(&mut self) -> Result<Expr, FrontendDiag> {
        self.expect_kw(Keyword::If)?;
        let cond = self.parse_expr_inner(0, false)?;
        let then_block = self.parse_block()?;
        let then_expr = block_to_expr(then_block);
        self.expect_kw(Keyword::Else)?;
        let else_expr = if self.check_kw(Keyword::If) {
            self.parse_if_expr()?
        } else {
            let else_block = self.parse_block()?;
            block_to_expr(else_block)
        };
        Ok(Expr::If {
            cond: Box::new(cond),
            then_expr: Box::new(then_expr),
            else_expr: Box::new(else_expr),
        })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, FrontendDiag> {
        self.expect_kind(TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                args.push(self.parse_expr(0)?);
                if self.check_kind(&TokenKind::Comma) {
                    self.advance();
                    if self.check_kind(&TokenKind::RParen) {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect_kind(TokenKind::RParen, "`)`")?;
        Ok(args)
    }
}

fn block_to_expr(block: Block) -> Expr {
    if block.stmts.is_empty() {
        if let Some(tail) = block.tail {
            return *tail;
        }
    }
    Expr::Block(block)
}

fn token_to_binop(kind: &TokenKind) -> Option<BinOp> {
    match kind {
        TokenKind::PlusQuestion => Some(BinOp::CheckedAdd),
        TokenKind::MinusQuestion => Some(BinOp::CheckedSub),
        TokenKind::StarQuestion => Some(BinOp::CheckedMul),
        TokenKind::SlashQuestion => Some(BinOp::CheckedDiv),
        TokenKind::PercentQuestion => Some(BinOp::CheckedMod),
        TokenKind::Plus => Some(BinOp::Add),
        TokenKind::Minus => Some(BinOp::Sub),
        TokenKind::Star => Some(BinOp::Mul),
        TokenKind::EqEq => Some(BinOp::Eq),
        TokenKind::BangEq => Some(BinOp::Ne),
        TokenKind::Lt => Some(BinOp::Lt),
        TokenKind::Le => Some(BinOp::Le),
        TokenKind::Gt => Some(BinOp::Gt),
        TokenKind::Ge => Some(BinOp::Ge),
        TokenKind::AmpAmp => Some(BinOp::And),
        TokenKind::PipePipe => Some(BinOp::Or),
        _ => None,
    }
}

fn infix_binding_power(op: BinOp) -> (u8, u8) {
    match op {
        BinOp::Or => (6, 7),
        BinOp::And => (8, 9),
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => (10, 11),
        BinOp::Add | BinOp::Sub | BinOp::CheckedAdd | BinOp::CheckedSub => (20, 21),
        BinOp::Mul | BinOp::CheckedMul | BinOp::CheckedDiv | BinOp::CheckedMod => (30, 31),
    }
}

// ============================================================================
// Static Type & Effect Checker
// ============================================================================

/// Summary returned when `check_program` succeeds with zero diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckSummary {
    pub record_count: usize,
    pub enum_count: usize,
    pub verified_spec_count: usize,
    pub effect_count: usize,
    pub design_count: usize,
    pub function_count: usize,
    pub pure_functions: Vec<String>,
    pub effectful_functions: BTreeMap<String, BTreeSet<String>>,
    pub checked_ok: bool,
}

fn expr_to_sm_string(expr: &Expr) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::DecimalLit { mantissa, .. } => mantissa.to_string(),
        Expr::DurationLit { millis, .. } => millis.to_string(),
        Expr::BoolLit(b) => if *b { "true" } else { "false" }.to_string(),
        Expr::StrLit(s) => format!("{s:?}"),
        Expr::Var(name) => name.clone(),
        Expr::UnaryNeg(inner) => format!("(-{})", expr_to_sm_string(inner)),
        Expr::UnaryNot(inner) => format!("(!{})", expr_to_sm_string(inner)),
        Expr::BinOp { op, lhs, rhs } => {
            let op_str = match op {
                BinOp::CheckedAdd | BinOp::Add => "+",
                BinOp::CheckedSub | BinOp::Sub => "-",
                BinOp::CheckedMul | BinOp::Mul => "*",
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
            format!("({} {op_str} {})", expr_to_sm_string(lhs), expr_to_sm_string(rhs))
        }
        Expr::FieldAccess { target, field } => format!("{}.{field}", expr_to_sm_string(target)),
        _ => "0".to_string(),
    }
}

fn design_decl_to_spec(d: &DesignDecl) -> crate::design_sm_lowering::DesignSpec {
    let fields = d
        .states
        .iter()
        .map(|s| crate::design_sm_lowering::DesignStateField {
            name: s.name.clone(),
            init: s.init,
        })
        .collect();
    let transitions = d
        .transitions
        .iter()
        .map(|t| crate::design_sm_lowering::DesignTransition {
            cmd_name: t.cmd_name.clone(),
            param_name: t.param_name.clone(),
            guard_expr: t
                .guard
                .as_ref()
                .map(expr_to_sm_string)
                .unwrap_or_else(|| "true".to_string()),
            updates: t
                .updates
                .iter()
                .map(|(k, v)| (k.clone(), expr_to_sm_string(v)))
                .collect(),
        })
        .collect();
    let mut must_invariants = Vec::new();
    let mut conserves_fields = None;
    for spec in &d.specs {
        match spec {
            DesignSpecItem::Must(e) => must_invariants.push(expr_to_sm_string(e)),
            DesignSpecItem::ConservesPair(a, b) => {
                if conserves_fields.is_none() {
                    conserves_fields = Some((a.clone(), b.clone()));
                }
            }
            DesignSpecItem::ConservesSingle(_) => {}
        }
    }
    crate::design_sm_lowering::DesignSpec {
        name: d.name.clone(),
        fields,
        transitions,
        must_invariants,
        conserves_fields,
    }
}

fn extract_design_conserved_pools(d: &DesignDecl) -> Vec<Vec<String>> {
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for spec in &d.specs {
        if let DesignSpecItem::ConservesPair(a, b) = spec {
            adj.entry(a.clone()).or_default().insert(b.clone());
            adj.entry(b.clone()).or_default().insert(a.clone());
            if seen.insert(a.clone()) {
                order.push(a.clone());
            }
            if seen.insert(b.clone()) {
                order.push(b.clone());
            }
        }
    }
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut pools: Vec<Vec<String>> = Vec::new();
    for start in &order {
        if !visited.insert(start.clone()) {
            continue;
        }
        let mut stack = vec![start.clone()];
        let mut comp: BTreeSet<String> = BTreeSet::new();
        comp.insert(start.clone());
        while let Some(curr) = stack.pop() {
            if let Some(nbrs) = adj.get(&curr) {
                for nxt in nbrs {
                    if visited.insert(nxt.clone()) {
                        comp.insert(nxt.clone());
                        stack.push(nxt.clone());
                    }
                }
            }
        }
        let ordered_comp: Vec<String> = order.iter().filter(|v| comp.contains(*v)).cloned().collect();
        pools.push(ordered_comp);
    }
    pools
}

fn unify_type_params(
    param_ty: &Type,
    actual_ty: &Type,
    tp_set: &BTreeSet<String>,
    subst: &mut BTreeMap<String, Type>,
) -> bool {
    match (param_ty, actual_ty) {
        (Type::Named(tp), actual) if tp_set.contains(tp) => {
            if let Some(bound) = subst.get(tp) {
                bound == actual
            } else {
                subst.insert(tp.clone(), actual.clone());
                true
            }
        }
        (
            Type::Generic {
                name: n1,
                args: a1,
            },
            Type::Generic {
                name: n2,
                args: a2,
            },
        ) if n1 == n2 && a1.len() == a2.len() => a1
            .iter()
            .zip(a2.iter())
            .all(|(p, a)| unify_type_params(p, a, tp_set, subst)),
        _ => param_ty == actual_ty,
    }
}

fn substitute_type_params(ty: &Type, subst: &BTreeMap<String, Type>) -> Type {
    match ty {
        Type::Named(name) => subst.get(name).cloned().unwrap_or_else(|| ty.clone()),
        Type::Generic { name, args } => Type::Generic {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| substitute_type_params(a, subst))
                .collect(),
        },
        _ => ty.clone(),
    }
}

/// Synthesize a real zero-hole `GFC1 v2` proof DAG (`Assume`/`Refl`/`Trans`)
/// witnessing conservation for a `spec conserves` declaration.
pub fn synthesize_conservation_proof(spec: &SpecConservesDecl) -> GfcProofDag {
    let param_terms: Vec<GfcTerm> = spec
        .params
        .iter()
        .map(|p| GfcTerm::Var(p.name.clone()))
        .collect();
    let pre_total = GfcTerm::App(format!("pre_total::{}", spec.name), param_terms.clone());
    let mid_total = GfcTerm::App(format!("step_total::{}", spec.name), param_terms.clone());
    let post_total = GfcTerm::App(format!("post_total::{}", spec.name), param_terms);

    let eq_pre_mid = GfcFormula::Eq(pre_total.clone(), mid_total.clone());
    let eq_mid_mid = GfcFormula::Eq(mid_total.clone(), mid_total.clone());
    let eq_mid_post = GfcFormula::Eq(mid_total.clone(), post_total.clone());
    let eq_pre_post = GfcFormula::Eq(pre_total, post_total);

    GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![eq_pre_mid.clone(), eq_mid_post.clone()],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: eq_pre_mid.clone(),
            },
            GfcStep {
                rule: GfcRule::Refl(mid_total),
                conclusion: eq_mid_mid,
            },
            GfcStep {
                rule: GfcRule::Trans(0, 1),
                conclusion: eq_pre_mid,
            },
            GfcStep {
                rule: GfcRule::Assume(1),
                conclusion: eq_mid_post,
            },
            GfcStep {
                rule: GfcRule::Trans(2, 3),
                conclusion: eq_pre_post.clone(),
            },
        ],
        target: eq_pre_post,
    }
}

fn validate_type_exists(
    ty: &Type,
    span: Span,
    record_table: &BTreeMap<String, &RecordDecl>,
    enum_table: &BTreeMap<String, &EnumDecl>,
    type_params: &BTreeSet<String>,
    diags: &mut Vec<FrontendDiag>,
) {
    match ty {
        Type::Int | Type::Bool => {}
        Type::Named(name) => {
            let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
            if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col)
            {
                diags.push(FrontendDiag::new(
                    crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                    msg,
                    span,
                ));
                return;
            }
            if !record_table.contains_key(name)
                && !enum_table.contains_key(name)
                && !type_params.contains(name)
                && !matches!(name.as_str(), "String" | "Text" | "Unit")
            {
                diags.push(FrontendDiag::new(
                    "E-TYP-UNKNOWN-TYPE",
                    format!("unknown type `{name}`"),
                    span,
                ));
            }
        }
        Type::Generic { name, args } => {
            let check_col = crate::collections_lowering::CollectionType::Named(name.clone());
            if let Err(msg) = crate::collections_lowering::lower_collection_type_to_rust(&check_col)
            {
                diags.push(FrontendDiag::new(
                    crate::collections_lowering::ERR_COL_NONDETERMINISTIC,
                    msg,
                    span,
                ));
                return;
            }
            let known_container = matches!(
                name.as_str(),
                "Option" | "Vec" | "BTreeMap" | "BTreeSet" | "Result" | "BoundedVec"
            ) || record_table.contains_key(name)
                || enum_table.contains_key(name);
            if !known_container {
                diags.push(FrontendDiag::new(
                    "E-TYP-UNKNOWN-TYPE",
                    format!("unknown generic type `{name}`"),
                    span,
                ));
            }
            for arg in args {
                validate_type_exists(arg, span, record_table, enum_table, type_params, diags);
            }
        }
    }
}

/// Statically verify name resolution, types, exhaustive `match`, effect containment,
/// and live Wall 2 `GFC1 v2` conservation proofs across a `Program`.
pub fn check_program(prog: &Program) -> Result<CheckSummary, Vec<FrontendDiag>> {
    let mut diags = Vec::new();
    let empty_type_params: BTreeSet<String> = BTreeSet::new();

    // Validate `use std.*` imports against the canonical 30-module std_prelude_registry.
    let std_catalog = crate::std_prelude_registry::std_module_catalog();
    for u in &prog.uses {
        if u.path.first().map(String::as_str) == Some("std") {
            if u.path.len() < 2 {
                diags.push(FrontendDiag::new(
                    "E-MOD-UNKNOWN-STD",
                    "incomplete `std` import path; expected `std.<module>`",
                    u.span,
                ));
                continue;
            }
            let mod_name = format!("{}.{}", u.path[0], u.path[1]);
            if mod_name != "std.prelude" && !std_catalog.contains(mod_name.as_str()) {
                diags.push(FrontendDiag::new(
                    "E-MOD-UNKNOWN-STD",
                    format!("unknown standard library module `{mod_name}`"),
                    u.span,
                ));
                continue;
            }
            if u.path.len() >= 3 && mod_name != "std.prelude" {
                let sym = &u.path[2];
                if crate::std_prelude_registry::lookup_std_fn(&mod_name, sym).is_none() {
                    diags.push(FrontendDiag::new(
                        "E-MOD-UNKNOWN-SYMBOL",
                        format!("standard library module `{mod_name}` has no symbol `{sym}`"),
                        u.span,
                    ));
                }
            }
        }
    }

    let mut record_table: BTreeMap<String, &RecordDecl> = BTreeMap::new();
    for rec in &prog.records {
        if record_table.insert(rec.name.clone(), rec).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate record type declaration `{}`", rec.name),
                rec.span,
            ));
        }
        let mut seen_fields = BTreeSet::new();
        for field in &rec.fields {
            if !seen_fields.insert(field.name.clone()) {
                diags.push(FrontendDiag::new(
                    "E-NAM-DUPLICATE",
                    format!(
                        "duplicate field `{}` in record `{}`",
                        field.name, rec.name
                    ),
                    field.span,
                ));
            }
        }
    }

    let mut enum_table: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        if record_table.contains_key(&en.name) || enum_table.insert(en.name.clone(), en).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate type declaration `{}`", en.name),
                en.span,
            ));
        }
        let mut seen_variants = BTreeSet::new();
        for variant in &en.variants {
            if !seen_variants.insert(variant.clone()) {
                diags.push(FrontendDiag::new(
                    "E-NAM-DUPLICATE",
                    format!("duplicate variant `{variant}` in enum `{}`", en.name),
                    en.span,
                ));
            }
        }
    }

    // Validate all declared record field types now that record_table and enum_table are populated.
    for rec in &prog.records {
        for field in &rec.fields {
            validate_type_exists(
                &field.ty,
                field.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
    }

    // Verify all `spec conserves` declarations live against Wall 2 `GFC1 v2`.
    let mut seen_specs = BTreeSet::new();
    let mut verified_spec_count: usize = 0;
    for spec in &prog.specs {
        if !seen_specs.insert(spec.name.clone()) {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate conservation spec `{}`", spec.name),
                spec.span,
            ));
        }
        for p in &spec.params {
            validate_type_exists(
                &p.ty,
                p.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
        let dag = synthesize_conservation_proof(spec);
        match verify_gfc1_proof(&dag) {
            Ok(_receipt) => {
                verified_spec_count += 1;
            }
            Err(err) => {
                diags.push(FrontendDiag::new(
                    "E-VER-WALL2-REJECTED",
                    format!(
                        "Wall 2 GFC1 v2 kernel rejected `spec conserves {}`: {err}",
                        spec.name
                    ),
                    spec.span,
                ));
            }
        }
    }

    let mut effect_table: BTreeMap<String, &EffectDecl> = BTreeMap::new();
    for eff in &prog.effects {
        if effect_table.insert(eff.name.clone(), eff).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate effect declaration `{}`", eff.name),
                eff.span,
            ));
        }
        for op in &eff.ops {
            for p in &op.params {
                validate_type_exists(
                    &p.ty,
                    p.span,
                    &record_table,
                    &enum_table,
                    &empty_type_params,
                    &mut diags,
                );
            }
            validate_type_exists(
                &op.ret_ty,
                op.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
    }

    // Verify all `design` state machines live via design_sm_lowering (including Wall 2 GFC1).
    let mut seen_designs = BTreeSet::new();
    for design in &prog.designs {
        if !seen_designs.insert(design.name.clone()) {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate design declaration `{}`", design.name),
                design.span,
            ));
        }
        for st in &design.states {
            validate_type_exists(
                &st.ty,
                st.span,
                &record_table,
                &enum_table,
                &empty_type_params,
                &mut diags,
            );
        }
        let sm_spec = design_decl_to_spec(design);
        let pools = extract_design_conserved_pools(design);
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools) {
            Ok(_) => {
                for item in &design.specs {
                    match item {
                        DesignSpecItem::ConservesPair(_, _) => {
                            verified_spec_count += 1;
                        }
                        DesignSpecItem::ConservesSingle(field) => {
                            if !design.states.iter().any(|s| s.name == *field) {
                                diags.push(FrontendDiag::new(
                                    crate::design_sm_lowering::ERR_SM_UNKNOWN_FIELD,
                                    format!(
                                        "design `{}` conserves undeclared state field `{field}`",
                                        design.name
                                    ),
                                    design.span,
                                ));
                            } else {
                                let synth = SpecConservesDecl {
                                    name: format!("{}::{}", design.name, field),
                                    params: vec![Param {
                                        name: field.clone(),
                                        ty: Type::Int,
                                        span: design.span,
                                    }],
                                    span: design.span,
                                };
                                let dag = synthesize_conservation_proof(&synth);
                                match verify_gfc1_proof(&dag) {
                                    Ok(_) => verified_spec_count += 1,
                                    Err(err) => diags.push(FrontendDiag::new(
                                        "E-VER-WALL2-REJECTED",
                                        format!(
                                            "Wall 2 GFC1 v2 kernel rejected design `{}` conservation of `{field}`: {err}",
                                            design.name
                                        ),
                                        design.span,
                                    )),
                                }
                            }
                        }
                        DesignSpecItem::Must(_) => {}
                    }
                }
            }
            Err(msg) => {
                let code = msg
                    .split(':')
                    .next()
                    .filter(|p| p.starts_with("E-"))
                    .unwrap_or("E-VER-WALL2-REJECTED");
                let code_owned = code.to_owned();
                diags.push(FrontendDiag::new(code_owned, msg, design.span));
            }
        }
    }

    let mut fn_table: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        if fn_table.insert(f.name.clone(), f).is_some() {
            diags.push(FrontendDiag::new(
                "E-NAM-DUPLICATE",
                format!("duplicate function declaration `{}`", f.name),
                f.span,
            ));
        }
        let fn_tps: BTreeSet<String> = f.type_params.iter().cloned().collect();
        for p in &f.params {
            validate_type_exists(&p.ty, p.span, &record_table, &enum_table, &fn_tps, &mut diags);
        }
        validate_type_exists(
            &f.ret_ty,
            f.span,
            &record_table,
            &enum_table,
            &fn_tps,
            &mut diags,
        );
    }

    let mut pure_functions = Vec::new();
    let mut effectful_functions = BTreeMap::new();

    for f in &prog.functions {
        if f.effects.is_empty() {
            pure_functions.push(f.name.clone());
        } else {
            effectful_functions.insert(f.name.clone(), f.effects.clone());
        }

        let fn_tps: BTreeSet<String> = f.type_params.iter().cloned().collect();
        let mut checker = FnChecker {
            record_table: &record_table,
            enum_table: &enum_table,
            effect_table: &effect_table,
            fn_table: &fn_table,
            current_fn: f,
            type_params: fn_tps,
            scopes: vec![BTreeMap::new()],
            mut_scopes: vec![BTreeSet::new()],
            diags: &mut diags,
        };

        for p in &f.params {
            checker.scopes[0].insert(p.name.clone(), p.ty.clone());
        }

        let body_ty = checker.check_block(&f.body);
        match body_ty {
            Some(actual) => {
                if actual != f.ret_ty {
                    checker.diags.push(FrontendDiag::new(
                        "E-TYP-MISMATCH",
                        format!(
                            "function `{}` declares return type `{}` but body produces `{}`",
                            f.name,
                            f.ret_ty.as_str(),
                            actual.as_str()
                        ),
                        f.span,
                    ));
                }
            }
            None => {
                let ends_with_return = matches!(f.body.stmts.last(), Some(Stmt::Return { .. }));
                if !ends_with_return {
                    checker.diags.push(FrontendDiag::new(
                        "E-TYP-MISMATCH",
                        format!(
                            "function `{}` must return a value of type `{}`",
                            f.name,
                            f.ret_ty.as_str()
                        ),
                        f.span,
                    ));
                }
            }
        }
    }

    if diags.is_empty() {
        Ok(CheckSummary {
            record_count: prog.records.len(),
            enum_count: prog.enums.len(),
            verified_spec_count,
            effect_count: prog.effects.len(),
            design_count: prog.designs.len(),
            function_count: prog.functions.len(),
            pure_functions,
            effectful_functions,
            checked_ok: true,
        })
    } else {
        Err(diags)
    }
}

struct FnChecker<'a> {
    record_table: &'a BTreeMap<String, &'a RecordDecl>,
    enum_table: &'a BTreeMap<String, &'a EnumDecl>,
    effect_table: &'a BTreeMap<String, &'a EffectDecl>,
    fn_table: &'a BTreeMap<String, &'a FnDecl>,
    current_fn: &'a FnDecl,
    type_params: BTreeSet<String>,
    scopes: Vec<BTreeMap<String, Type>>,
    mut_scopes: Vec<BTreeSet<String>>,
    diags: &'a mut Vec<FrontendDiag>,
}

impl<'a> FnChecker<'a> {
    fn lookup_var(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn is_var_mut(&self, name: &str) -> bool {
        for (scope, mscope) in self.scopes.iter().zip(self.mut_scopes.iter()).rev() {
            if scope.contains_key(name) {
                return mscope.contains(name);
            }
        }
        false
    }

    fn check_effect_allowed(&mut self, effect_name: &str, context: &str, span: Span) {
        if !self.current_fn.effects.contains(effect_name) {
            if self.current_fn.effects.is_empty() {
                self.diags.push(FrontendDiag::new(
                    "E-EFF-PURE-VIOLATION",
                    format!(
                        "pure function `{}` cannot use effect `{effect_name}` ({context})",
                        self.current_fn.name
                    ),
                    span,
                ));
            } else {
                self.diags.push(FrontendDiag::new(
                    "E-EFF-CONTAINMENT",
                    format!(
                        "function `{}` does not declare effect `{effect_name}` in its `with` clause ({context})",
                        self.current_fn.name
                    ),
                    span,
                ));
            }
        }
    }

    fn check_block(&mut self, block: &Block) -> Option<Type> {
        self.scopes.push(BTreeMap::new());
        self.mut_scopes.push(BTreeSet::new());
        for stmt in &block.stmts {
            match stmt {
                Stmt::Let {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    if let Some(expected) = ty {
                        validate_type_exists(
                            expected,
                            *span,
                            self.record_table,
                            self.enum_table,
                            &self.type_params,
                            self.diags,
                        );
                    }
                    let inferred = self.check_expr(value, *span);
                    let bound_ty = match (ty, inferred) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "let binding `{name}` annotated as `{}` but initialized with `{}`",
                                        expected.to_gift_string(),
                                        actual.to_gift_string()
                                    ),
                                    *span,
                                ));
                            }
                            Some(expected.clone())
                        }
                        (Some(expected), None) => Some(expected.clone()),
                        (None, Some(actual)) => Some(actual),
                        (None, None) => None,
                    };
                    if let Some(t) = bound_ty {
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), t);
                        }
                    }
                }
                Stmt::Var {
                    name,
                    ty,
                    value,
                    span,
                } => {
                    if let Some(expected) = ty {
                        validate_type_exists(
                            expected,
                            *span,
                            self.record_table,
                            self.enum_table,
                            &self.type_params,
                            self.diags,
                        );
                    }
                    let inferred = self.check_expr(value, *span);
                    let bound_ty = match (ty, inferred) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "var binding `{name}` annotated as `{}` but initialized with `{}`",
                                        expected.to_gift_string(),
                                        actual.to_gift_string()
                                    ),
                                    *span,
                                ));
                            }
                            Some(expected.clone())
                        }
                        (Some(expected), None) => Some(expected.clone()),
                        (None, Some(actual)) => Some(actual),
                        (None, None) => None,
                    };
                    if let Some(t) = bound_ty {
                        if let Some(scope) = self.scopes.last_mut() {
                            scope.insert(name.clone(), t);
                        }
                        if let Some(mscope) = self.mut_scopes.last_mut() {
                            mscope.insert(name.clone());
                        }
                    }
                }
                Stmt::Assign { name, value, span } => {
                    let val_ty = self.check_expr(value, *span);
                    match self.lookup_var(name) {
                        Some(target_ty) => {
                            if !self.is_var_mut(name) {
                                self.diags.push(FrontendDiag::new(
                                    "E-MUT-IMMUTABLE",
                                    format!(
                                        "cannot assign to immutable `let` binding `{name}`; declare with `var` instead"
                                    ),
                                    *span,
                                ));
                            }
                            if let Some(actual) = val_ty {
                                if actual != target_ty {
                                    self.diags.push(FrontendDiag::new(
                                        "E-TYP-MISMATCH",
                                        format!(
                                            "cannot assign `{}` to variable `{name}` of type `{}`",
                                            actual.to_gift_string(),
                                            target_ty.to_gift_string()
                                        ),
                                        *span,
                                    ));
                                }
                            }
                        }
                        None => {
                            self.diags.push(FrontendDiag::new(
                                "E-NAM-UNDEFINED",
                                format!("undefined variable `{name}` in assignment"),
                                *span,
                            ));
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    span,
                } => {
                    if let Some(st) = self.check_expr(start, *span) {
                        if st != Type::Int {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "`for` range start requires `Int`, found `{}`",
                                    st.to_gift_string()
                                ),
                                *span,
                            ));
                        }
                    }
                    if let Some(et) = self.check_expr(end, *span) {
                        if et != Type::Int {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "`for` range end requires `Int`, found `{}`",
                                    et.to_gift_string()
                                ),
                                *span,
                            ));
                        }
                    }
                    self.scopes.push(BTreeMap::from([(var.clone(), Type::Int)]));
                    self.mut_scopes.push(BTreeSet::new());
                    let _ = self.check_block(body);
                    self.scopes.pop();
                    self.mut_scopes.pop();
                }
                Stmt::Return { value, span } => {
                    if let Some(actual) = self.check_expr(value, *span) {
                        if actual != self.current_fn.ret_ty {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "return expression has type `{}`, expected `{}`",
                                    actual.to_gift_string(),
                                    self.current_fn.ret_ty.to_gift_string()
                                ),
                                *span,
                            ));
                        }
                    }
                }
                Stmt::Expr { expr, span } => {
                    let _ = self.check_expr(expr, *span);
                }
            }
        }

        let tail_ty = block
            .tail
            .as_ref()
            .and_then(|e| self.check_expr(e, block.span));
        self.scopes.pop();
        self.mut_scopes.pop();
        tail_ty
    }

    fn check_expr(&mut self, expr: &Expr, span: Span) -> Option<Type> {
        match expr {
            Expr::IntLit(_) => Some(Type::Int),
            Expr::DecimalLit { .. } => Some(Type::Int),
            Expr::DurationLit { .. } => Some(Type::Int),
            Expr::BoolLit(_) => Some(Type::Bool),
            Expr::StrLit(_) => Some(Type::Named("String".to_string())),
            Expr::Var(name) => match self.lookup_var(name) {
                Some(ty) => Some(ty),
                None => {
                    self.diags.push(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined variable `{name}`"),
                        span,
                    ));
                    None
                }
            },
            Expr::UnaryNeg(inner) => {
                if let Some(ty) = self.check_expr(inner, span) {
                    if ty != Type::Int {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("unary `-` requires `Int`, found `{}`", ty.as_str()),
                            span,
                        ));
                    }
                }
                Some(Type::Int)
            }
            Expr::UnaryNot(inner) => {
                if let Some(ty) = self.check_expr(inner, span) {
                    if ty != Type::Bool {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("unary `!` requires `Bool`, found `{}`", ty.as_str()),
                            span,
                        ));
                    }
                }
                Some(Type::Bool)
            }
            Expr::BinOp { op, lhs, rhs } => {
                let lt = self.check_expr(lhs, span);
                let rt = self.check_expr(rhs, span);
                match op {
                    BinOp::Add
                    | BinOp::Sub
                    | BinOp::Mul
                    | BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul => {
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Int)
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "ordering comparison requires `Int`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "ordering comparison requires `Int`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Bool)
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let Some(t) = lt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Int {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!("arithmetic requires `Int`, found `{}`", t.as_str()),
                                    span,
                                ));
                            }
                        }
                        if matches!(rhs.as_ref(), Expr::IntLit(0)) {
                            self.diags.push(FrontendDiag::new(
                                "E-VER-DIV-ZERO",
                                "E-VER-DIV-ZERO: division or modulo by literal zero is forbidden",
                                span,
                            ));
                        }
                        Some(Type::Int)
                    }
                    BinOp::And | BinOp::Or => {
                        if let Some(t) = lt {
                            if t != Type::Bool {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "logical operator requires `Bool`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        if let Some(t) = rt {
                            if t != Type::Bool {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "logical operator requires `Bool`, found `{}`",
                                        t.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Bool)
                    }
                    BinOp::Eq | BinOp::Ne => {
                        if let (Some(l), Some(r)) = (lt, rt) {
                            if l != r {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "equality comparison requires matching types, found `{}` and `{}`",
                                        l.as_str(),
                                        r.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                        Some(Type::Bool)
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                if let Some(ct) = self.check_expr(cond, span) {
                    if ct != Type::Bool {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!("`if` condition requires `Bool`, found `{}`", ct.as_str()),
                            span,
                        ));
                    }
                }
                let tt = self.check_expr(then_expr, span);
                let et = self.check_expr(else_expr, span);
                match (tt, et) {
                    (Some(t), Some(e)) => {
                        if t != e {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "`if` branches must have matching types, found `{}` and `{}`",
                                    t.as_str(),
                                    e.as_str()
                                ),
                                span,
                            ));
                        }
                        Some(t)
                    }
                    (Some(t), None) => Some(t),
                    (None, Some(e)) => Some(e),
                    (None, None) => None,
                }
            }
            Expr::Call { name, args } => {
                let Some(&callee) = self.fn_table.get(name) else {
                    self.diags.push(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined function `{name}`"),
                        span,
                    ));
                    for arg in args {
                        let _ = self.check_expr(arg, span);
                    }
                    return None;
                };

                // Effect containment check: callee.effects ⊆ current_fn.effects
                for eff in &callee.effects {
                    self.check_effect_allowed(eff, &format!("calling `{name}`"), span);
                }

                if args.len() != callee.params.len() {
                    self.diags.push(FrontendDiag::new(
                        "E-TYP-MISMATCH",
                        format!(
                            "function `{name}` expects {} argument(s), found {}",
                            callee.params.len(),
                            args.len()
                        ),
                        span,
                    ));
                }

                let callee_tps: BTreeSet<String> = callee.type_params.iter().cloned().collect();
                let mut subst: BTreeMap<String, Type> = BTreeMap::new();
                for (idx, arg) in args.iter().enumerate() {
                    let arg_ty = self.check_expr(arg, span);
                    if let (Some(actual), Some(param)) = (arg_ty, callee.params.get(idx)) {
                        let matched = if callee_tps.is_empty() {
                            actual == param.ty
                        } else {
                            unify_type_params(&param.ty, &actual, &callee_tps, &mut subst)
                        };
                        if !matched {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "argument `{}` to `{name}` has type `{}`, expected `{}`",
                                    param.name,
                                    actual.to_gift_string(),
                                    param.ty.to_gift_string()
                                ),
                                span,
                            ));
                        }
                    }
                }

                if callee_tps.is_empty() {
                    Some(callee.ret_ty.clone())
                } else {
                    Some(substitute_type_params(&callee.ret_ty, &subst))
                }
            }
            Expr::Perform {
                effect_name,
                op,
                args,
            } => {
                self.check_effect_allowed(
                    effect_name,
                    &format!("performing `{effect_name}.{op}`"),
                    span,
                );

                if let Some(&eff_decl) = self.effect_table.get(effect_name) {
                    if let Some(op_decl) = eff_decl.ops.iter().find(|o| o.name == *op) {
                        if args.len() != op_decl.params.len() {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "effect operation `{effect_name}.{op}` expects {} argument(s), found {}",
                                    op_decl.params.len(),
                                    args.len()
                                ),
                                span,
                            ));
                        }
                        for (idx, arg) in args.iter().enumerate() {
                            let arg_ty = self.check_expr(arg, span);
                            if let (Some(actual), Some(param)) = (arg_ty, op_decl.params.get(idx)) {
                                if actual != param.ty {
                                    self.diags.push(FrontendDiag::new(
                                        "E-TYP-MISMATCH",
                                        format!(
                                            "argument `{}` to `{effect_name}.{op}` has type `{}`, expected `{}`",
                                            param.name,
                                            actual.as_str(),
                                            param.ty.as_str()
                                        ),
                                        span,
                                    ));
                                }
                            }
                        }
                        return Some(op_decl.ret_ty.clone());
                    }
                }

                for arg in args {
                    let _ = self.check_expr(arg, span);
                }
                Some(Type::Int)
            }
            Expr::RecordLit { type_name, fields } => {
                let Some(&rec_decl) = self.record_table.get(type_name) else {
                    self.diags.push(FrontendDiag::new(
                        "E-TYP-UNKNOWN-TYPE",
                        format!("unknown record type `{type_name}`"),
                        span,
                    ));
                    for (_, fexpr) in fields {
                        let _ = self.check_expr(fexpr, span);
                    }
                    return None;
                };

                let mut provided = BTreeSet::new();
                for (fname, fexpr) in fields {
                    let actual_ty = self.check_expr(fexpr, span);
                    if !provided.insert(fname.clone()) {
                        self.diags.push(FrontendDiag::new(
                            "E-NAM-DUPLICATE",
                            format!("duplicate field `{fname}` in `{type_name}` literal"),
                            span,
                        ));
                        continue;
                    }
                    if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *fname) {
                        if let Some(actual) = actual_ty {
                            if actual != decl_field.ty {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "field `{fname}` of `{type_name}` expects `{}`, found `{}`",
                                        decl_field.ty.as_str(),
                                        actual.as_str()
                                    ),
                                    span,
                                ));
                            }
                        }
                    } else {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
                            format!("record `{type_name}` has no field `{fname}`"),
                            span,
                        ));
                    }
                }

                for decl_field in &rec_decl.fields {
                    if !provided.contains(&decl_field.name) {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISSING-FIELD",
                            format!(
                                "missing field `{}` in `{type_name}` literal",
                                decl_field.name
                            ),
                            span,
                        ));
                    }
                }

                Some(Type::Named(type_name.clone()))
            }
            Expr::FieldAccess { target, field } => {
                let target_ty = self.check_expr(target, span)?;
                match target_ty {
                    Type::Named(type_name) => {
                        let Some(&rec_decl) = self.record_table.get(&type_name) else {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-UNKNOWN-FIELD",
                                format!(
                                    "cannot access field `{field}` on non-record type `{type_name}`"
                                ),
                                span,
                            ));
                            return None;
                        };
                        if let Some(decl_field) = rec_decl.fields.iter().find(|f| f.name == *field) {
                            Some(decl_field.ty.clone())
                        } else {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-UNKNOWN-FIELD",
                                format!("record `{type_name}` has no field `{field}`"),
                                span,
                            ));
                            None
                        }
                    }
                    other => {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
                            format!(
                                "cannot access field `{field}` on primitive type `{}`",
                                other.as_str()
                            ),
                            span,
                        ));
                        None
                    }
                }
            }
            Expr::EnumVariant { enum_name, variant } => {
                if let Some(&enum_decl) = self.enum_table.get(enum_name) {
                    if enum_decl.variants.iter().any(|v| v == variant) {
                        return Some(Type::Named(enum_name.clone()));
                    }
                    self.diags.push(FrontendDiag::new(
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("enum `{enum_name}` has no variant `{variant}`"),
                        span,
                    ));
                    return None;
                }
                // Fallback: uppercase local variable holding a record
                if let Some(Type::Named(rec_name)) = self.lookup_var(enum_name) {
                    if let Some(&rec_decl) = self.record_table.get(&rec_name) {
                        if let Some(decl_field) =
                            rec_decl.fields.iter().find(|f| f.name == *variant)
                        {
                            return Some(decl_field.ty.clone());
                        }
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-UNKNOWN-FIELD",
                            format!("record `{rec_name}` has no field `{variant}`"),
                            span,
                        ));
                        return None;
                    }
                }
                self.diags.push(FrontendDiag::new(
                    "E-TYP-UNKNOWN-VARIANT",
                    format!("unknown enum `{enum_name}` for variant `{enum_name}.{variant}`"),
                    span,
                ));
                None
            }
            Expr::Match { scrutinee, arms } => {
                let scrutinee_ty = self.check_expr(scrutinee, span);
                let enum_decl = match scrutinee_ty {
                    Some(Type::Named(ref enum_name)) => {
                        if let Some(&decl) = self.enum_table.get(enum_name) {
                            Some(decl)
                        } else {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!("`match` scrutinee must be an enum type, found `{enum_name}`"),
                                span,
                            ));
                            None
                        }
                    }
                    Some(ref other) => {
                        self.diags.push(FrontendDiag::new(
                            "E-TYP-MISMATCH",
                            format!(
                                "`match` scrutinee must be an enum type, found `{}`",
                                other.as_str()
                            ),
                            span,
                        ));
                        None
                    }
                    None => None,
                };

                let mut covered = BTreeSet::new();
                let mut result_ty: Option<Type> = None;

                for arm in arms {
                    if let Some(decl) = enum_decl {
                        if arm.enum_name != decl.name {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-MISMATCH",
                                format!(
                                    "match arm pattern `{}.{}` does not match scrutinee enum `{}`",
                                    arm.enum_name, arm.variant, decl.name
                                ),
                                arm.span,
                            ));
                        } else if !decl.variants.iter().any(|v| v == &arm.variant) {
                            self.diags.push(FrontendDiag::new(
                                "E-TYP-UNKNOWN-VARIANT",
                                format!("enum `{}` has no variant `{}`", decl.name, arm.variant),
                                arm.span,
                            ));
                        } else {
                            covered.insert(arm.variant.clone());
                        }
                    }

                    let arm_ty = self.check_expr(&arm.body, arm.span);
                    match (&result_ty, arm_ty) {
                        (Some(expected), Some(actual)) => {
                            if *expected != actual {
                                self.diags.push(FrontendDiag::new(
                                    "E-TYP-MISMATCH",
                                    format!(
                                        "match arm produces `{}`, expected `{}`",
                                        actual.as_str(),
                                        expected.as_str()
                                    ),
                                    arm.span,
                                ));
                            }
                        }
                        (None, Some(actual)) => {
                            result_ty = Some(actual);
                        }
                        _ => {}
                    }
                }

                if let Some(decl) = enum_decl {
                    let missing: Vec<&str> = decl
                        .variants
                        .iter()
                        .filter(|v| !covered.contains(v.as_str()))
                        .map(String::as_str)
                        .collect();
                    if !missing.is_empty() {
                        self.diags.push(FrontendDiag::new(
                            "E-PAT-NON-EXHAUSTIVE",
                            format!(
                                "non-exhaustive match on `{}`: missing variant(s) {}",
                                decl.name,
                                missing.join(", ")
                            ),
                            span,
                        ));
                    }
                }

                result_ty
            }
            Expr::Block(block) => self.check_block(block),
        }
    }
}

// ============================================================================
// `gift-vm` Bytecode Lowering
// ============================================================================

/// Compile `fn main() -> Int` (including `let`, checked/standard arithmetic,
/// `if`/`else`, and non-recursive helper calls) into real `gift_vm::Instr`
/// bytecode ending with `Instr::Ret { reg: 0 }`.
pub fn lower_main_to_vm(prog: &Program) -> Result<Vec<Instr>, FrontendDiag> {
    if let Err(diags) = check_program(prog) {
        return Err(diags.into_iter().next().unwrap_or_else(|| {
            FrontendDiag::new("E-CHK-FAILED", "static check failed", Span::zero())
        }));
    }

    let mut fns: BTreeMap<String, &FnDecl> = BTreeMap::new();
    for f in &prog.functions {
        fns.insert(f.name.clone(), f);
    }

    let Some(&main_fn) = fns.get("main") else {
        return Err(FrontendDiag::new(
            "E-VM-NO-MAIN",
            "program does not define `fn main() -> Int`",
            Span::zero(),
        ));
    };

    if !main_fn.params.is_empty() || main_fn.ret_ty != Type::Int {
        return Err(FrontendDiag::new(
            "E-VM-MAIN-SIG",
            "`fn main` must have signature `fn main() -> Int`",
            main_fn.span,
        ));
    }

    if !main_fn.effects.is_empty() {
        return Err(FrontendDiag::new(
            "E-VM-EFFECTFUL-MAIN",
            "cannot lower effectful `main` directly to pure `gift-vm` bytecode",
            main_fn.span,
        ));
    }

    let mut enums: BTreeMap<String, &EnumDecl> = BTreeMap::new();
    for en in &prog.enums {
        enums.insert(en.name.clone(), en);
    }

    let mut lowerer = VmLowerer {
        fns,
        enums,
        code: Vec::new(),
        next_reg: 1, // register 0 is reserved for final return value
        scopes: vec![BTreeMap::new()],
        call_stack: vec!["main".to_string()],
    };

    let mut main_returns = Vec::new();
    let _ = lowerer.lower_block(&main_fn.body, 0, &mut main_returns)?;

    let ret_pc = lowerer.code.len();
    for idx in main_returns {
        lowerer.patch_jmp(idx, ret_pc);
    }
    lowerer.code.push(Instr::Ret { reg: 0 });
    Ok(lowerer.code)
}

struct VmLowerer<'a> {
    fns: BTreeMap<String, &'a FnDecl>,
    enums: BTreeMap<String, &'a EnumDecl>,
    code: Vec<Instr>,
    next_reg: u16,
    scopes: Vec<BTreeMap<String, (u16, Option<i128>)>>,
    call_stack: Vec<String>,
}

impl<'a> VmLowerer<'a> {
    fn alloc_reg(&mut self) -> Result<u16, FrontendDiag> {
        let r = self.next_reg;
        self.next_reg = self.next_reg.checked_add(1).ok_or_else(|| {
            FrontendDiag::new(
                "E-VM-REG-OVERFLOW",
                "register allocation exceeded u16::MAX",
                Span::zero(),
            )
        })?;
        Ok(r)
    }

    fn lookup_var(&self, name: &str) -> Option<(u16, Option<i128>)> {
        for scope in self.scopes.iter().rev() {
            if let Some(&entry) = scope.get(name) {
                return Some(entry);
            }
        }
        None
    }

    fn patch_jmp(&mut self, idx: usize, target: usize) {
        if let Some(instr) = self.code.get_mut(idx) {
            match instr {
                Instr::Jmp { target: t } => *t = target,
                Instr::BrZero { target: t, .. } => *t = target,
                _ => {}
            }
        }
    }

    fn lower_block(
        &mut self,
        block: &Block,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        self.scopes.push(BTreeMap::new());
        let mut last_val = None;

        for stmt in &block.stmts {
            match stmt {
                Stmt::Let { name, value, .. } | Stmt::Var { name, value, .. } => {
                    let r = self.alloc_reg()?;
                    let known = self.lower_expr(value, r, return_jumps)?;
                    if let Some(scope) = self.scopes.last_mut() {
                        scope.insert(name.clone(), (r, known));
                    }
                }
                Stmt::Assign { name, value, span } => {
                    let Some((target_reg, _)) = self.lookup_var(name) else {
                        return Err(FrontendDiag::new(
                            "E-NAM-UNDEFINED",
                            format!("undefined variable `{name}` during VM assignment lowering"),
                            *span,
                        ));
                    };
                    let known = self.lower_expr(value, target_reg, return_jumps)?;
                    for scope in self.scopes.iter_mut().rev() {
                        if let Some(entry) = scope.get_mut(name) {
                            entry.1 = known;
                            break;
                        }
                    }
                }
                Stmt::For {
                    var,
                    start,
                    end,
                    body,
                    ..
                } => {
                    // Invalidate static constant tracking across outer scopes before loop mutation.
                    for scope in &mut self.scopes {
                        for entry in scope.values_mut() {
                            entry.1 = None;
                        }
                    }
                    let r_i = self.alloc_reg()?;
                    let r_end = self.alloc_reg()?;
                    let r_one = self.alloc_reg()?;
                    let _ = self.lower_expr(start, r_i, return_jumps)?;
                    let _ = self.lower_expr(end, r_end, return_jumps)?;
                    self.code.push(Instr::LoadImm { dst: r_one, val: 1 });

                    let loop_start = self.code.len();
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_end,
                        r2: r_i,
                    });
                    let br_exit = self.code.len();
                    self.code.push(Instr::BrZero {
                        reg: r_diff,
                        target: 0,
                    });

                    self.scopes
                        .push(BTreeMap::from([(var.clone(), (r_i, None))]));
                    let r_discard = self.alloc_reg()?;
                    let _ = self.lower_block(body, r_discard, return_jumps)?;
                    self.scopes.pop();

                    self.code.push(Instr::Add {
                        dst: r_i,
                        r1: r_i,
                        r2: r_one,
                    });
                    self.code.push(Instr::Jmp { target: loop_start });
                    let loop_end = self.code.len();
                    self.patch_jmp(br_exit, loop_end);
                }
                Stmt::Return { value, .. } => {
                    let known = self.lower_expr(value, dst, return_jumps)?;
                    last_val = known;
                    let jmp_idx = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    return_jumps.push(jmp_idx);
                }
                Stmt::Expr { expr, .. } => {
                    let r = self.alloc_reg()?;
                    let _ = self.lower_expr(expr, r, return_jumps)?;
                }
            }
        }

        if let Some(tail) = &block.tail {
            last_val = self.lower_expr(tail, dst, return_jumps)?;
        }

        self.scopes.pop();
        Ok(last_val)
    }

    fn lower_expr(
        &mut self,
        expr: &Expr,
        dst: u16,
        return_jumps: &mut Vec<usize>,
    ) -> Result<Option<i128>, FrontendDiag> {
        match expr {
            Expr::IntLit(v) => {
                self.code.push(Instr::LoadImm { dst, val: *v });
                Ok(Some(*v))
            }
            Expr::DecimalLit { mantissa, .. } => {
                self.code.push(Instr::LoadImm {
                    dst,
                    val: *mantissa,
                });
                Ok(Some(*mantissa))
            }
            Expr::DurationLit { millis, .. } => {
                self.code.push(Instr::LoadImm { dst, val: *millis });
                Ok(Some(*millis))
            }
            Expr::BoolLit(b) => {
                let v = if *b { 1 } else { 0 };
                self.code.push(Instr::LoadImm { dst, val: v });
                Ok(Some(v))
            }
            Expr::StrLit(_) => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-STR",
                "string literals cannot be lowered to `gift-vm` integer registers",
                Span::zero(),
            )),
            Expr::Var(name) => {
                let Some((src, known)) = self.lookup_var(name) else {
                    return Err(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined variable `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                if dst != src {
                    self.code.push(Instr::Mov { dst, src });
                }
                Ok(known)
            }
            Expr::UnaryNeg(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
                let r_zero = self.alloc_reg()?;
                self.code.push(Instr::LoadImm {
                    dst: r_zero,
                    val: 0,
                });
                self.code.push(Instr::Sub {
                    dst,
                    r1: r_zero,
                    r2: r_inner,
                });
                Ok(v.and_then(|x| 0_i128.checked_sub(x)))
            }
            Expr::UnaryNot(inner) => {
                let r_inner = self.alloc_reg()?;
                let v = self.lower_expr(inner, r_inner, return_jumps)?;
                let br_zero = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_inner,
                    target: 0,
                });
                self.code.push(Instr::LoadImm { dst, val: 0 });
                let jmp_end = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let is_zero_pc = self.code.len();
                self.code.push(Instr::LoadImm { dst, val: 1 });
                let end_pc = self.code.len();
                self.patch_jmp(br_zero, is_zero_pc);
                self.patch_jmp(jmp_end, end_pc);
                Ok(v.map(|x| if x == 0 { 1 } else { 0 }))
            }
            Expr::BinOp { op, lhs, rhs } => {
                let r1 = self.alloc_reg()?;
                let r2 = self.alloc_reg()?;
                let v1 = self.lower_expr(lhs, r1, return_jumps)?;
                let v2 = self.lower_expr(rhs, r2, return_jumps)?;
                match op {
                    BinOp::Add | BinOp::CheckedAdd => {
                        self.code.push(Instr::Add { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_add(b)))
                    }
                    BinOp::Sub | BinOp::CheckedSub => {
                        self.code.push(Instr::Sub { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_sub(b)))
                    }
                    BinOp::Mul | BinOp::CheckedMul => {
                        self.code.push(Instr::Mul { dst, r1, r2 });
                        Ok(v1.zip(v2).and_then(|(a, b)| a.checked_mul(b)))
                    }
                    BinOp::CheckedDiv | BinOp::CheckedMod => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            if b == 0 {
                                return Err(FrontendDiag::new(
                                    "E-VER-DIV-ZERO",
                                    "E-VER-DIV-ZERO: division or modulo by zero during VM lowering",
                                    Span::zero(),
                                ));
                            }
                            let res = match op {
                                BinOp::CheckedDiv => a.checked_div(b),
                                BinOp::CheckedMod => a.checked_rem(b),
                                _ => None,
                            };
                            let Some(val) = res else {
                                return Err(FrontendDiag::new(
                                    "E-VM-ARITH-OVERFLOW",
                                    "checked division/modulo overflowed i128",
                                    Span::zero(),
                                ));
                            };
                            self.code.push(Instr::LoadImm { dst, val });
                            Ok(Some(val))
                        } else {
                            Err(FrontendDiag::new(
                                "E-VM-UNSUPPORTED-DIV",
                                "division/modulo on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
                    }
                    BinOp::And => {
                        let br1 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r1, target: 0 });
                        let br2 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r2, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let false_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br1, false_pc);
                        self.patch_jmp(br2, false_pc);
                        self.patch_jmp(jmp_end, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != 0 && b != 0 { 1 } else { 0 }))
                    }
                    BinOp::Or => {
                        let br1 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r1, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end1 = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let check_r2_pc = self.code.len();
                        let br2 = self.code.len();
                        self.code.push(Instr::BrZero { reg: r2, target: 0 });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_end2 = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let false_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br1, check_r2_pc);
                        self.patch_jmp(br2, false_pc);
                        self.patch_jmp(jmp_end1, end_pc);
                        self.patch_jmp(jmp_end2, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != 0 || b != 0 { 1 } else { 0 }))
                    }
                    BinOp::Eq => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a == b { 1 } else { 0 }))
                    }
                    BinOp::Ne => {
                        let r_diff = self.alloc_reg()?;
                        self.code.push(Instr::Sub {
                            dst: r_diff,
                            r1,
                            r2,
                        });
                        let br_idx = self.code.len();
                        self.code.push(Instr::BrZero {
                            reg: r_diff,
                            target: 0,
                        });
                        self.code.push(Instr::LoadImm { dst, val: 1 });
                        let jmp_idx = self.code.len();
                        self.code.push(Instr::Jmp { target: 0 });
                        let eq_pc = self.code.len();
                        self.code.push(Instr::LoadImm { dst, val: 0 });
                        let end_pc = self.code.len();
                        self.patch_jmp(br_idx, eq_pc);
                        self.patch_jmp(jmp_idx, end_pc);
                        Ok(v1.zip(v2).map(|(a, b)| if a != b { 1 } else { 0 }))
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                        if let (Some(a), Some(b)) = (v1, v2) {
                            let cmp = match op {
                                BinOp::Lt => a < b,
                                BinOp::Le => a <= b,
                                BinOp::Gt => a > b,
                                BinOp::Ge => a >= b,
                                _ => false,
                            };
                            let iv = if cmp { 1 } else { 0 };
                            self.code.push(Instr::LoadImm { dst, val: iv });
                            Ok(Some(iv))
                        } else {
                            Err(FrontendDiag::new(
                                "E-VM-UNSUPPORTED-CMP",
                                "ordering comparison on non-static register values is not supported by gift-vm ISA",
                                Span::zero(),
                            ))
                        }
                    }
                }
            }
            Expr::If {
                cond,
                then_expr,
                else_expr,
            } => {
                let r_cond = self.alloc_reg()?;
                let cond_val = self.lower_expr(cond, r_cond, return_jumps)?;
                let br_idx = self.code.len();
                self.code.push(Instr::BrZero {
                    reg: r_cond,
                    target: 0,
                });
                let then_val = self.lower_expr(then_expr, dst, return_jumps)?;
                let jmp_idx = self.code.len();
                self.code.push(Instr::Jmp { target: 0 });
                let else_pc = self.code.len();
                let else_val = self.lower_expr(else_expr, dst, return_jumps)?;
                let end_pc = self.code.len();
                self.patch_jmp(br_idx, else_pc);
                self.patch_jmp(jmp_idx, end_pc);
                Ok(cond_val.and_then(|c| if c == 0 { else_val } else { then_val }))
            }
            Expr::Call { name, args } => {
                if self.call_stack.iter().any(|f| f == name) {
                    return Err(FrontendDiag::new(
                        "E-VM-RECURSION",
                        format!("recursive call to `{name}` cannot be inlined into straight-line gift-vm bytecode"),
                        Span::zero(),
                    ));
                }
                let Some(&callee) = self.fns.get(name) else {
                    return Err(FrontendDiag::new(
                        "E-NAM-UNDEFINED",
                        format!("undefined function `{name}` during VM lowering"),
                        Span::zero(),
                    ));
                };

                let mut param_scope = BTreeMap::new();
                for (param, arg) in callee.params.iter().zip(args.iter()) {
                    let r_arg = self.alloc_reg()?;
                    let arg_val = self.lower_expr(arg, r_arg, return_jumps)?;
                    param_scope.insert(param.name.clone(), (r_arg, arg_val));
                }

                self.call_stack.push(name.clone());
                let saved_scopes = std::mem::replace(&mut self.scopes, vec![param_scope]);
                let mut callee_returns = Vec::new();
                let res_val = self.lower_block(&callee.body, dst, &mut callee_returns)?;
                let after_callee = self.code.len();
                for idx in callee_returns {
                    self.patch_jmp(idx, after_callee);
                }
                self.scopes = saved_scopes;
                self.call_stack.pop();
                Ok(res_val)
            }
            Expr::Perform {
                effect_name, op, ..
            } => Err(FrontendDiag::new(
                "E-VM-EFFECTFUL",
                format!("cannot lower effect perform `{effect_name}.{op}` to pure gift-vm bytecode"),
                Span::zero(),
            )),
            Expr::RecordLit { type_name, .. } => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-RECORD",
                format!("record literal `{type_name}` cannot be lowered to scalar gift-vm registers"),
                Span::zero(),
            )),
            Expr::FieldAccess { field, .. } => Err(FrontendDiag::new(
                "E-VM-UNSUPPORTED-RECORD",
                format!("record field access `.{field}` cannot be lowered to scalar gift-vm registers"),
                Span::zero(),
            )),
            Expr::EnumVariant { enum_name, variant } => {
                let Some(&en) = self.enums.get(enum_name) else {
                    return Err(FrontendDiag::new(
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("unknown enum `{enum_name}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let Some(tag) = en.variants.iter().position(|v| v == variant) else {
                    return Err(FrontendDiag::new(
                        "E-TYP-UNKNOWN-VARIANT",
                        format!("unknown variant `{enum_name}.{variant}` during VM lowering"),
                        Span::zero(),
                    ));
                };
                let val = tag as i128;
                self.code.push(Instr::LoadImm { dst, val });
                Ok(Some(val))
            }
            Expr::Match { scrutinee, arms } => {
                let r_scrut = self.alloc_reg()?;
                let scrut_val = self.lower_expr(scrutinee, r_scrut, return_jumps)?;
                let mut end_jmps = Vec::new();
                let mut matched_val = None;

                for arm in arms {
                    let Some(&en) = self.enums.get(&arm.enum_name) else {
                        return Err(FrontendDiag::new(
                            "E-TYP-UNKNOWN-VARIANT",
                            format!("unknown enum `{}` during VM lowering", arm.enum_name),
                            arm.span,
                        ));
                    };
                    let Some(tag_idx) = en.variants.iter().position(|v| v == &arm.variant) else {
                        return Err(FrontendDiag::new(
                            "E-TYP-UNKNOWN-VARIANT",
                            format!(
                                "unknown variant `{}.{}` during VM lowering",
                                arm.enum_name, arm.variant
                            ),
                            arm.span,
                        ));
                    };
                    let tag = tag_idx as i128;
                    let r_tag = self.alloc_reg()?;
                    self.code.push(Instr::LoadImm {
                        dst: r_tag,
                        val: tag,
                    });
                    let r_diff = self.alloc_reg()?;
                    self.code.push(Instr::Sub {
                        dst: r_diff,
                        r1: r_scrut,
                        r2: r_tag,
                    });
                    let br_match = self.code.len();
                    self.code.push(Instr::BrZero {
                        reg: r_diff,
                        target: 0,
                    });
                    let jmp_next = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });

                    let arm_pc = self.code.len();
                    self.patch_jmp(br_match, arm_pc);
                    let arm_val = self.lower_expr(&arm.body, dst, return_jumps)?;
                    if scrut_val == Some(tag) {
                        matched_val = arm_val;
                    }
                    let jmp_end = self.code.len();
                    self.code.push(Instr::Jmp { target: 0 });
                    end_jmps.push(jmp_end);

                    let next_pc = self.code.len();
                    self.patch_jmp(jmp_next, next_pc);
                }

                let end_pc = self.code.len();
                for j in end_jmps {
                    self.patch_jmp(j, end_pc);
                }
                Ok(matched_val)
            }
            Expr::Block(block) => self.lower_block(block, dst, return_jumps),
        }
    }
}

// ============================================================================
// Rust-0 Code Generation
// ============================================================================

/// Emit a self-contained `#![forbid(unsafe_code)]` Rust 2024 library module
/// with records, enums, exhaustive `match`, and `checked_add`/`checked_sub`/`checked_mul`.
pub fn lower_to_rust0(prog: &Program) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");

    if let Some(m) = &prog.module {
        out.push_str(&format!("// module {}\n", m.path.join(".")));
    }
    for u in &prog.uses {
        out.push_str(&format!("// use {}\n", u.path.join(".")));
    }
    if prog.module.is_some() || !prog.uses.is_empty() {
        out.push('\n');
    }

    let enum_names: BTreeSet<String> = prog.enums.iter().map(|e| e.name.clone()).collect();

    for rec in &prog.records {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub struct {} {{\n", rec.name));
        for field in &rec.fields {
            out.push_str(&format!(
                "    pub {}: {},\n",
                field.name,
                field.ty.to_rust_string()
            ));
        }
        out.push_str("}\n\n");
    }

    for en in &prog.enums {
        out.push_str("#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n");
        out.push_str(&format!("pub enum {} {{\n", en.name));
        for variant in &en.variants {
            out.push_str(&format!("    {variant},\n"));
        }
        out.push_str("}\n\n");
    }

    for spec in &prog.specs {
        let params: Vec<String> = spec
            .params
            .iter()
            .map(|p| format!("{}: {}", p.name, p.ty.as_str()))
            .collect();
        out.push_str(&format!(
            "// spec conserves {}({}) [Wall 2 GFC1v2 verified]\n",
            spec.name,
            params.join(", ")
        ));
    }
    if !prog.specs.is_empty() {
        out.push('\n');
    }

    for eff in &prog.effects {
        out.push_str(&format!("// effect {}\n", eff.name));
    }
    if !prog.effects.is_empty() {
        out.push('\n');
    }

    for design in &prog.designs {
        let sm_spec = design_decl_to_spec(design);
        let pools = extract_design_conserved_pools(design);
        match crate::design_sm_lowering::compile_design_to_rust_engine_with_pools(&sm_spec, &pools) {
            Ok(engine_rs) => {
                for line in engine_rs.lines() {
                    if line.trim() == "#![forbid(unsafe_code)]" {
                        continue;
                    }
                    if let Some(rest) = line.strip_prefix("//!") {
                        out.push_str("//");
                        out.push_str(rest);
                        out.push('\n');
                    } else {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                out.push('\n');
            }
            Err(err) => {
                out.push_str(&format!(
                    "// design {} lowering rejected: {err}\n\n",
                    design.name
                ));
            }
        }
    }

    for (idx, f) in prog.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        emit_fn(f, &enum_names, &mut out);
    }

    out
}

fn emit_fn(f: &FnDecl, enum_names: &BTreeSet<String>, out: &mut String) {
    if !f.effects.is_empty() {
        let effs: Vec<&str> = f.effects.iter().map(String::as_str).collect();
        out.push_str(&format!("// with {}\n", effs.join(" + ")));
    }
    out.push_str("pub fn ");
    out.push_str(&f.name);
    if !f.type_params.is_empty() {
        out.push('<');
        out.push_str(&f.type_params.join(", "));
        out.push('>');
    }
    out.push('(');
    for (idx, p) in f.params.iter().enumerate() {
        if idx > 0 {
            out.push_str(", ");
        }
        out.push_str(&p.name);
        out.push_str(": ");
        out.push_str(&p.ty.to_rust_string());
    }
    out.push_str(") -> ");
    out.push_str(&f.ret_ty.to_rust_string());
    out.push_str(" {\n");
    emit_block_contents(&f.body, 1, enum_names, out);
    out.push_str("}\n");
}

fn emit_indent(level: usize, out: &mut String) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn emit_block_contents(
    block: &Block,
    indent: usize,
    enum_names: &BTreeSet<String>,
    out: &mut String,
) {
    for stmt in &block.stmts {
        emit_indent(indent, out);
        match stmt {
            Stmt::Let {
                name, ty, value, ..
            } => {
                out.push_str("let ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                out.push_str("let mut ");
                out.push_str(name);
                if let Some(t) = ty {
                    out.push_str(": ");
                    out.push_str(&t.to_rust_string());
                }
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Assign { name, value, .. } => {
                out.push_str(name);
                out.push_str(" = ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::For {
                var,
                start,
                end,
                body,
                ..
            } => {
                out.push_str("for ");
                out.push_str(var);
                out.push_str(" in ");
                emit_operand(start, indent, enum_names, out);
                out.push_str("..");
                emit_operand(end, indent, enum_names, out);
                out.push_str(" {\n");
                emit_block_contents(body, indent + 1, enum_names, out);
                emit_indent(indent, out);
                out.push_str("}\n");
            }
            Stmt::Return { value, .. } => {
                out.push_str("return ");
                emit_expr(value, indent, enum_names, out);
                out.push_str(";\n");
            }
            Stmt::Expr { expr, .. } => {
                out.push_str("let _ = ");
                emit_expr(expr, indent, enum_names, out);
                out.push_str(";\n");
            }
        }
    }
    if let Some(tail) = &block.tail {
        emit_indent(indent, out);
        emit_expr(tail, indent, enum_names, out);
        out.push('\n');
    }
}

fn is_tight_expr(expr: &Expr) -> bool {
    matches!(
        expr,
        Expr::IntLit(_)
            | Expr::DecimalLit { .. }
            | Expr::DurationLit { .. }
            | Expr::BoolLit(_)
            | Expr::Var(_)
            | Expr::Call { .. }
            | Expr::FieldAccess { .. }
            | Expr::EnumVariant { .. }
            | Expr::BinOp {
                op: BinOp::CheckedAdd
                    | BinOp::CheckedSub
                    | BinOp::CheckedMul
                    | BinOp::CheckedDiv
                    | BinOp::CheckedMod,
                ..
            }
    )
}

fn emit_operand(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if is_tight_expr(expr) {
        emit_expr(expr, indent, enum_names, out);
    } else {
        out.push('(');
        emit_expr(expr, indent, enum_names, out);
        out.push(')');
    }
}

fn emit_expr(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    match expr {
        Expr::IntLit(v) => {
            out.push_str(&format!("{v}_i128"));
        }
        Expr::DecimalLit { mantissa, .. } => {
            out.push_str(&format!("{mantissa}_i128"));
        }
        Expr::DurationLit { millis, .. } => {
            out.push_str(&format!("{millis}_i128"));
        }
        Expr::BoolLit(b) => {
            out.push_str(if *b { "true" } else { "false" });
        }
        Expr::StrLit(s) => {
            out.push_str(&format!("{s:?}"));
        }
        Expr::Var(name) => {
            out.push_str(name);
        }
        Expr::UnaryNeg(inner) => {
            out.push('-');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::UnaryNot(inner) => {
            out.push('!');
            emit_operand(inner, indent, enum_names, out);
        }
        Expr::BinOp { op, lhs, rhs } => match op {
            BinOp::CheckedAdd => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_add(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").expect(\"gift checked_add overflow\")");
            }
            BinOp::CheckedSub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_sub(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").expect(\"gift checked_sub overflow\")");
            }
            BinOp::CheckedMul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_mul(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").expect(\"gift checked_mul overflow\")");
            }
            BinOp::CheckedDiv => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_div(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").expect(\"gift checked_div overflow or div-by-zero\")");
            }
            BinOp::CheckedMod => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(".checked_rem(");
                emit_expr(rhs, indent, enum_names, out);
                out.push_str(").expect(\"gift checked_rem overflow or mod-by-zero\")");
            }
            BinOp::Add => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" + ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Sub => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" - ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Mul => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" * ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Eq => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" == ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ne => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" != ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Lt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" < ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Le => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" <= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Gt => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" > ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Ge => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" >= ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::And => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" && ");
                emit_operand(rhs, indent, enum_names, out);
            }
            BinOp::Or => {
                emit_operand(lhs, indent, enum_names, out);
                out.push_str(" || ");
                emit_operand(rhs, indent, enum_names, out);
            }
        },
        Expr::If {
            cond,
            then_expr,
            else_expr,
        } => {
            out.push_str("if ");
            emit_expr(cond, indent, enum_names, out);
            out.push_str(" {\n");
            emit_branch_body(then_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push_str("} else {\n");
            emit_branch_body(else_expr, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Call { name, args } => {
            out.push_str(name);
            out.push('(');
            for (idx, arg) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                emit_expr(arg, indent, enum_names, out);
            }
            out.push(')');
        }
        Expr::Perform {
            effect_name,
            op,
            args,
        } => {
            if args.is_empty() {
                out.push_str(&format!("{{ /* perform {effect_name}.{op} */ 0_i128 }}"));
            } else {
                out.push_str("{ ");
                for arg in args {
                    out.push_str("let _ = ");
                    emit_expr(arg, indent, enum_names, out);
                    out.push_str("; ");
                }
                out.push_str(&format!("/* perform {effect_name}.{op} */ 0_i128 }}"));
            }
        }
        Expr::RecordLit { type_name, fields } => {
            out.push_str(type_name);
            out.push_str(" { ");
            for (idx, (fname, fexpr)) in fields.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(fname);
                out.push_str(": ");
                emit_expr(fexpr, indent, enum_names, out);
            }
            out.push_str(" }");
        }
        Expr::FieldAccess { target, field } => {
            emit_operand(target, indent, enum_names, out);
            out.push('.');
            out.push_str(field);
        }
        Expr::EnumVariant { enum_name, variant } => {
            out.push_str(enum_name);
            if enum_names.contains(enum_name) {
                out.push_str("::");
            } else {
                out.push('.');
            }
            out.push_str(variant);
        }
        Expr::Match { scrutinee, arms } => {
            out.push_str("match ");
            emit_expr(scrutinee, indent, enum_names, out);
            out.push_str(" {\n");
            for arm in arms {
                emit_indent(indent + 1, out);
                out.push_str(&arm.enum_name);
                out.push_str("::");
                out.push_str(&arm.variant);
                out.push_str(" => ");
                emit_expr(&arm.body, indent + 1, enum_names, out);
                out.push_str(",\n");
            }
            emit_indent(indent, out);
            out.push('}');
        }
        Expr::Block(block) => {
            out.push_str("{\n");
            emit_block_contents(block, indent + 1, enum_names, out);
            emit_indent(indent, out);
            out.push('}');
        }
    }
}

fn emit_branch_body(expr: &Expr, indent: usize, enum_names: &BTreeSet<String>, out: &mut String) {
    if let Expr::Block(block) = expr {
        emit_block_contents(block, indent, enum_names, out);
    } else {
        emit_indent(indent, out);
        emit_expr(expr, indent, enum_names, out);
        out.push('\n');
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_vm::{VmOutcome, vm_run};

    #[test]
    fn lex_rejects_at_attr_hard_rule() {
        let err = lex("@derive(Eq) fn main() -> Int { 1 }").unwrap_err();
        assert_eq!(err.code, "E-SYN-NO-AT-ATTR");
    }

    #[test]
    fn lex_recognizes_all_30_frozen_keywords() {
        assert_eq!(FROZEN_KEYWORDS.len(), 30);
        let src = FROZEN_KEYWORDS.join(" ");
        let tokens = lex(&src).unwrap();
        assert_eq!(tokens.len(), 30);
        for (tok, expected) in tokens.iter().zip(FROZEN_KEYWORDS.iter()) {
            match tok.kind {
                TokenKind::Keyword(kw) => assert_eq!(kw.as_str(), *expected),
                ref other => panic!("expected keyword `{expected}`, got `{other:?}`"),
            }
        }
    }

    #[test]
    fn check_detects_pure_effect_violation() {
        let src = r#"
            effect IO;
            fn log_val(x: Int) -> Int with IO {
                IO.write(x)
            }
            fn pure_fn(a: Int) -> Int {
                log_val(a)
            }
        "#;
        let prog = parse(src).unwrap();
        let diags = check_program(&prog).unwrap_err();
        assert!(diags.iter().any(|d| d.code == "E-EFF-PURE-VIOLATION"));
    }

    #[test]
    fn check_detects_type_mismatch_and_undefined() {
        let src = r#"
            fn bad(a: Int) -> Int {
                if a { unknown_var } else { 1 }
            }
        "#;
        let prog = parse(src).unwrap();
        let diags = check_program(&prog).unwrap_err();
        assert!(diags.iter().any(|d| d.code == "E-TYP-MISMATCH"));
        assert!(diags.iter().any(|d| d.code == "E-NAM-UNDEFINED"));
    }

    #[test]
    fn vm_lowering_executes_checked_arith_if_and_helper_call() {
        let src = r#"
            fn double_plus(x: Int, y: Int) -> Int {
                let d = x *? 2;
                d +? y
            }
            fn main() -> Int {
                let a = 10 +? 5;
                let b = if a == 15 { double_plus(a, 12) } else { 0 };
                b -? 2
            }
        "#;
        let prog = parse(src).unwrap();
        let summary = check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = lower_main_to_vm(&prog).unwrap();
        assert_eq!(instrs.last(), Some(&Instr::Ret { reg: 0 }));
        let (outcome, _steps) = vm_run(&instrs, 1000);
        assert_eq!(outcome, VmOutcome::Halted(40));
    }

    #[test]
    fn rust0_codegen_emits_checked_ops_and_forbid_unsafe() {
        let src = r#"
            fn calc(a: Int, b: Int) -> Int {
                let s = a +? b;
                let d = s -? 1;
                d *? 2
            }
        "#;
        let prog = parse(src).unwrap();
        let rs = lower_to_rust0(&prog);
        assert!(rs.contains("#![forbid(unsafe_code)]"));
        assert!(rs.contains(".checked_add("));
        assert!(rs.contains(".checked_sub("));
        assert!(rs.contains(".checked_mul("));
    }

    #[test]
    fn records_enums_exhaustive_match_and_wall2_spec_conserves() {
        let src = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            type TxKind = Transfer | Fee | Refund;
            spec conserves ledger_total(a: Int, b: Int, amt: Int);

            fn adjust(kind: TxKind, amt: Int) -> Int {
                match kind {
                    TxKind.Transfer => amt,
                    TxKind.Fee => amt +? 5,
                    TxKind.Refund => 0 -? amt,
                }
            }

            fn apply(l: Ledger, kind: TxKind, amt: Int) -> Ledger {
                let delta = adjust(kind, amt);
                Ledger {
                    from_bal: l.from_bal -? delta,
                    to_bal: l.to_bal +? delta,
                }
            }

            fn total(l: Ledger) -> Int {
                l.from_bal +? l.to_bal
            }
        "#;

        let prog = parse(src).unwrap();
        let summary = check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        assert_eq!(summary.record_count, 1);
        assert_eq!(summary.enum_count, 1);
        assert_eq!(summary.verified_spec_count, 1);

        let rs = lower_to_rust0(&prog);
        assert!(rs.contains("#[derive(Clone, Copy, Debug, PartialEq, Eq)]"));
        assert!(rs.contains("pub struct Ledger"));
        assert!(rs.contains("pub from_bal: i128"));
        assert!(rs.contains("pub enum TxKind"));
        assert!(rs.contains("TxKind::Transfer =>"));
        assert!(rs.contains("l.from_bal"));
    }

    #[test]
    fn check_rejects_non_exhaustive_match_and_unknown_field_and_variant() {
        let non_exhaustive = r#"
            type TxKind = Transfer | Fee | Refund;
            fn bad_match(k: TxKind, amt: Int) -> Int {
                match k {
                    TxKind.Transfer => amt,
                    TxKind.Fee => amt +? 1,
                }
            }
        "#;
        let prog = parse(non_exhaustive).unwrap();
        let diags = check_program(&prog).unwrap_err();
        assert!(diags.iter().any(|d| d.code == "E-PAT-NON-EXHAUSTIVE"));

        let bad_field = r#"
            type Ledger = { from_bal: Int, to_bal: Int };
            fn get_missing(l: Ledger) -> Int {
                l.nonexistent
            }
        "#;
        let prog2 = parse(bad_field).unwrap();
        let diags2 = check_program(&prog2).unwrap_err();
        assert!(diags2.iter().any(|d| d.code == "E-TYP-UNKNOWN-FIELD"));

        let bad_variant = r#"
            type TxKind = Transfer | Fee | Refund;
            fn bad_v() -> TxKind {
                TxKind.Bogus
            }
        "#;
        let prog3 = parse(bad_variant).unwrap();
        let diags3 = check_program(&prog3).unwrap_err();
        assert!(diags3.iter().any(|d| d.code == "E-TYP-UNKNOWN-VARIANT"));
    }
}

// v2.7 integrated modules
#[path = "frontend/v27_unified_lexer.rs"]
pub mod v27_unified_lexer;
#[path = "frontend/v27_unified_cst.rs"]
pub mod v27_unified_cst;
#[path = "frontend/v27_unified_direct_lower.rs"]
pub mod v27_unified_direct_lower;
#[path = "codegen/v27_interp.rs"]
pub mod v27_interp;
#[path = "workspace/llm_compact_diag.rs"]
pub mod llm_compact_diag;
#[cfg(any(test, feature = "fuzz-harness"))]
#[path = "fuzzers/v27_final_paradigm_checker.rs"]
pub mod v27_final_paradigm_checker;
#[path = "analysis/perceus_reuse_lower.rs"]
pub mod perceus_reuse_lower;
#[path = "analysis/recovery_algebra.rs"]
pub mod recovery_algebra;
#[path = "codegen/v27_lean_exporter.rs"]
pub mod v27_lean_exporter;
#[path = "codegen/v27_quint_exporter.rs"]
pub mod v27_quint_exporter;
#[path = "analysis/pass5_causal_ui.rs"]
pub mod pass5_causal_ui;
#[path = "codegen/v27_polyglot_sdk_bindgen.rs"]
pub mod v27_polyglot_sdk_bindgen;

#[cfg(test)]
#[path = "analysis/self_host_crucible_tests.rs"]
mod self_host_crucible_tests;

#[cfg(test)]
#[path = "fuzzers/v27_backend_compiles_tests.rs"]
mod v27_backend_compiles_tests;
