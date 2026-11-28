// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Diagnostic normalization and Stage 0-5 error translation for the single-spine driver.

use super::{STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::SpineDiagnostic;
use crate::spine_stage3_thir::ThirDiagnostic;
use crate::spine_stage4_mir::MirDiagnostic;
use crate::spine_stage5_verify::VerifyDiagnostic;

use crate::diagnostic_catalog_ssot::{
    ERR_E_TYP_POLY_RECURSION,
};

const ERR_PREFIX_E_DESUGAR: &str = "E-DESUGAR-";
const ERR_E_DESUGAR_AMBIGUOUS_VARIANT: &str = "E-DESUGAR-AMBIGUOUS-VARIANT";
const ERR_E_DESUGAR_MALFORMED_CLOSURE: &str = "E-DESUGAR-MALFORMED-CLOSURE";
const ERR_E_DESUGAR_MALFORMED_CONSERVES: &str = "E-DESUGAR-MALFORMED-CONSERVES";
const ERR_E_DESUGAR_MALFORMED_DOT_VARIANT: &str = "E-DESUGAR-MALFORMED-DOT-VARIANT";
const ERR_E_DESUGAR_MALFORMED_GUARD: &str = "E-DESUGAR-MALFORMED-GUARD";
const ERR_E_DESUGAR_MALFORMED_MATCH_ARM: &str = "E-DESUGAR-MALFORMED-MATCH-ARM";
const ERR_E_DESUGAR_MALFORMED_PIPE: &str = "E-DESUGAR-MALFORMED-PIPE";
const ERR_E_DESUGAR_MALFORMED_SPREAD: &str = "E-DESUGAR-MALFORMED-SPREAD";
const ERR_E_DESUGAR_OVERFLOW_CONSERVES: &str = "E-DESUGAR-OVERFLOW-CONSERVES";
const ERR_E_DESUGAR_SYNTAX: &str = "E-DESUGAR-SYNTAX";
const ERR_E_DESUGAR_UNKNOWN_CONSERVED_STATE: &str = "E-DESUGAR-UNKNOWN-CONSERVED-STATE";
const ERR_E_DESUGAR_UNKNOWN_RECORD_SPREAD: &str = "E-DESUGAR-UNKNOWN-RECORD-SPREAD";
const ERR_E_DESUGAR_UNKNOWN_VARIANT: &str = "E-DESUGAR-UNKNOWN-VARIANT";
const ERR_E_DESUGAR_UNTERMINATED_COMMENT: &str = "E-DESUGAR-UNTERMINATED-COMMENT";
const ERR_E_DESUGAR_UNTERMINATED_STRING: &str = "E-DESUGAR-UNTERMINATED-STRING";
const ERR_PREFIX_E_EFF_HANDLE: &str = "E-EFF-HANDLE-";
const ERR_PREFIX_E_GEN: &str = "E-GEN-";
const ERR_PREFIX_E_PAT: &str = "E-PAT-";
const ERR_E_SYN_CLOSURE_UNCLOSED: &str = "E-SYN-CLOSURE-UNCLOSED";
const ERR_E_SYN_PIPE_EMPTY_LHS: &str = "E-SYN-PIPE-EMPTY-LHS";
const ERR_E_SYN_PIPE_EMPTY_RHS: &str = "E-SYN-PIPE-EMPTY-RHS";
const ERR_E_SYN_SPREAD_UNKNOWN_FIELD: &str = "E-SYN-SPREAD-UNKNOWN-FIELD";
const ERR_E_SYN_SPREAD_UNKNOWN_RECORD: &str = "E-SYN-SPREAD-UNKNOWN-RECORD";
const ERR_E_TYP_AMBIGUOUS_VARIANT: &str = "E-TYP-AMBIGUOUS-VARIANT";
const ERR_PREFIX_E_TYP_GENERIC: &str = "E-TYP-GENERIC-";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";
const ERR_PREFIX_E_VER: &str = "E-VER-";

fn desugar_fix_hint(code: &str) -> String {
    match code {
        ERR_E_DESUGAR_AMBIGUOUS_VARIANT | ERR_E_TYP_AMBIGUOUS_VARIANT => {
            "Qualify the variant with its explicit enum name (e.g. `EnumName.Variant`) to remove ambiguity."
                .to_string()
        }
        ERR_E_DESUGAR_UNKNOWN_VARIANT | ERR_E_TYP_UNKNOWN_VARIANT => {
            "Check the variant spelling or declare it in a `type` enum definition in this module."
                .to_string()
        }
        ERR_E_DESUGAR_MALFORMED_PIPE | ERR_E_SYN_PIPE_EMPTY_LHS | ERR_E_SYN_PIPE_EMPTY_RHS => {
            "Ensure `|>` has a valid value expression on the left and a function call or `|x| expr` closure on the right."
                .to_string()
        }
        ERR_E_DESUGAR_MALFORMED_CLOSURE | ERR_E_SYN_CLOSURE_UNCLOSED => {
            "Write inline pipe closures as `|param| expr` with a single parameter name, closing `|`, and body expression."
                .to_string()
        }
        ERR_E_DESUGAR_UNKNOWN_RECORD_SPREAD
        | ERR_E_DESUGAR_MALFORMED_SPREAD
        | ERR_E_SYN_SPREAD_UNKNOWN_RECORD
        | ERR_E_SYN_SPREAD_UNKNOWN_FIELD => {
            "Use `RecordName { ..base, field: value }` with a declared record type and valid `field: value` overrides."
                .to_string()
        }
        ERR_E_DESUGAR_MALFORMED_MATCH_ARM
        | ERR_E_DESUGAR_MALFORMED_GUARD
        | ERR_E_DESUGAR_MALFORMED_DOT_VARIANT => {
            "Write match arms as `Enum.Variant [when guard] => expr`, separated by commas inside `{ ... }`."
                .to_string()
        }
        ERR_E_DESUGAR_MALFORMED_CONSERVES
        | ERR_E_DESUGAR_UNKNOWN_CONSERVED_STATE
        | ERR_E_DESUGAR_OVERFLOW_CONSERVES => {
            "List declared integer state variables separated by `+` in `spec conserves a + b;` within checked integer bounds."
                .to_string()
        }
        ERR_E_TYP_POLY_RECURSION => {
            "Keep recursive generic instantiations at invariant type parameters so specialization terminates."
                .to_string()
        }
        _ if code.starts_with(ERR_PREFIX_E_GEN) || code.starts_with(ERR_PREFIX_E_TYP_GENERIC) => {
            "Supply the exact number and types of generic arguments required by the generic function or record signature."
                .to_string()
        }
        _ if code.starts_with(ERR_PREFIX_E_EFF_HANDLE) => {
            "Check the `handle` block syntax and ensure every handled effect operation matches its `effect` declaration."
                .to_string()
        }
        _ => "Correct the surface syntax construct at the reported line and column so lowering can proceed."
            .to_string(),
    }
}

/// Parses a Stage 0 surface desugarer error string of the form
/// `"[CODE] message (line L, col C)"` into a proof-grade [`UnifiedDiagnostic`]
/// with exact source-line witness, 3-step derivation chain, and concrete fix hint.
pub fn parse_desugar_diagnostic(file: &str, source: &str, err: &str) -> UnifiedDiagnostic {
    let trimmed = err.trim();
    let (code, after_code) = if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(close_bracket) = rest.find(']') {
            let parsed_code = rest[..close_bracket].trim();
            let code_str = if parsed_code.is_empty() {
                ERR_E_DESUGAR_SYNTAX
            } else {
                parsed_code
            };
            (code_str.to_string(), rest[close_bracket + 1..].trim())
        } else {
            (ERR_E_DESUGAR_SYNTAX.to_string(), trimmed)
        }
    } else {
        (ERR_E_DESUGAR_SYNTAX.to_string(), trimmed)
    };

    let mut line = 1usize;
    let mut col = 1usize;
    let mut message = after_code.to_string();

    if let Some(open_paren) = after_code.rfind("(line ")
        && let Some(suffix) = after_code[open_paren..].strip_prefix("(line ")
        && let Some(inner) = suffix.strip_suffix(')')
        && let Some((line_part, col_part)) = inner.split_once(", col ")
        && let (Ok(parsed_line), Ok(parsed_col)) = (
            line_part.trim().parse::<usize>(),
            col_part.trim().parse::<usize>(),
        )
    {
        line = parsed_line.max(1);
        col = parsed_col.max(1);
        message = after_code[..open_paren].trim().to_string();
    }

    if message.is_empty() {
        message = trimmed.to_string();
    }

    let witness_text = match source
        .lines()
        .nth(line.saturating_sub(1))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(src_line) => format!("line {line}: {src_line}"),
        None => format!("{file}:{line}:{col}: {code}"),
    };

    let derivation = vec![
        format!("Stage 0 surface lowering in `{file}` at line {line}, column {col}"),
        format!("surface rule `{code}` rejected construct: {message}"),
        format!("offending source context: {witness_text}"),
    ];
    let fix_hint = desugar_fix_hint(&code);

    UnifiedDiagnostic {
        code,
        stage: STAGE_1_2.to_string(),
        file: file.to_string(),
        line,
        col,
        message,
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

pub(super) fn is_stage0_lexer_error(code: &str) -> bool {
    matches!(
        code,
        ERR_E_DESUGAR_UNTERMINATED_STRING | ERR_E_DESUGAR_UNTERMINATED_COMMENT
    )
}

pub(super) fn is_direct_stage0_error(code: &str) -> bool {
    if is_stage0_lexer_error(code) {
        return false;
    }
    code.starts_with(ERR_PREFIX_E_DESUGAR)
        || code.starts_with(ERR_PREFIX_E_GEN)
        || code.starts_with(ERR_PREFIX_E_TYP_GENERIC)
        || code.starts_with(ERR_PREFIX_E_EFF_HANDLE)
        || matches!(
            code,
            ERR_E_TYP_AMBIGUOUS_VARIANT
                | ERR_E_TYP_UNKNOWN_VARIANT
                | ERR_E_TYP_POLY_RECURSION
                | ERR_E_SYN_PIPE_EMPTY_LHS
                | ERR_E_SYN_PIPE_EMPTY_RHS
                | ERR_E_SYN_CLOSURE_UNCLOSED
                | ERR_E_SYN_SPREAD_UNKNOWN_RECORD
                | ERR_E_SYN_SPREAD_UNKNOWN_FIELD
        )
}

pub(super) fn from_stage1(d: SpineDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_1_2.to_string(),
        file: d.file,
        line: d.line.max(1),
        col: d.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

pub(super) fn from_stage3(file: &str, d: ThirDiagnostic) -> UnifiedDiagnostic {
    let witness = if d.code.starts_with(ERR_PREFIX_E_PAT) || d.code.starts_with(ERR_PREFIX_E_VER) {
        Some(format!("witness: {}", d.message))
    } else {
        None
    };
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_3.to_string(),
        file: file.to_string(),
        line: d.span.line.max(1),
        col: d.span.col.max(1),
        message: d.message,
        derivation: d.derivation,
        witness,
        fix_hint: d.fix_hint,
    }
}

pub(super) fn from_stage4(file: &str, d: MirDiagnostic) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_4.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!("[fn `{}`] {}", d.function, d.message),
        derivation: vec![format!(
            "MIR/CFG/Pattern analysis in function `{}`",
            d.function
        )],
        witness: d.witness,
        fix_hint: d.fix_hint,
    }
}

pub(super) fn from_stage5(file: &str, d: VerifyDiagnostic) -> UnifiedDiagnostic {
    let witness = if d.counterexample.is_empty() {
        None
    } else {
        let pairs: Vec<String> = d
            .counterexample
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        Some(format!("{{{}}}", pairs.join(", ")))
    };
    UnifiedDiagnostic {
        code: d.code,
        stage: STAGE_5.to_string(),
        file: file.to_string(),
        line: 1,
        col: 1,
        message: format!(
            "[design `{}` transition `{}`] {}",
            d.design_name, d.transition, d.reason
        ),
        derivation: vec![
            format!("WP VCGen over design `{}`", d.design_name),
            format!(
                "Transition `{}` violated conservation/non-negativity invariant",
                d.transition
            ),
        ],
        witness,
        fix_hint: d.fix_hint,
    }
}
