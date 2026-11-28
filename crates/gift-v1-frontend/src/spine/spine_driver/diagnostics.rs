// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-CONST-00)

//! Diagnostic normalization and Stage 0-5 error translation for the single-spine driver.

use super::{STAGE_1_2, STAGE_3, STAGE_4, STAGE_5, UnifiedDiagnostic};
use crate::spine_stage1_cst_hir::SpineDiagnostic;
use crate::spine_stage3_thir::ThirDiagnostic;
use crate::spine_stage4_mir::MirDiagnostic;
use crate::spine_stage5_verify::VerifyDiagnostic;

fn desugar_fix_hint(code: &str) -> String {
    match code {
        "E-DESUGAR-AMBIGUOUS-VARIANT" | "E-TYP-AMBIGUOUS-VARIANT" => {
            "Qualify the variant with its explicit enum name (e.g. `EnumName.Variant`) to remove ambiguity."
                .to_string()
        }
        "E-DESUGAR-UNKNOWN-VARIANT" | "E-TYP-UNKNOWN-VARIANT" => {
            "Check the variant spelling or declare it in a `type` enum definition in this module."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-PIPE" | "E-SYN-PIPE-EMPTY-LHS" | "E-SYN-PIPE-EMPTY-RHS" => {
            "Ensure `|>` has a valid value expression on the left and a function call or `|x| expr` closure on the right."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-CLOSURE" | "E-SYN-CLOSURE-UNCLOSED" => {
            "Write inline pipe closures as `|param| expr` with a single parameter name, closing `|`, and body expression."
                .to_string()
        }
        "E-DESUGAR-UNKNOWN-RECORD-SPREAD"
        | "E-DESUGAR-MALFORMED-SPREAD"
        | "E-SYN-SPREAD-UNKNOWN-RECORD"
        | "E-SYN-SPREAD-UNKNOWN-FIELD" => {
            "Use `RecordName { ..base, field: value }` with a declared record type and valid `field: value` overrides."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-MATCH-ARM"
        | "E-DESUGAR-MALFORMED-GUARD"
        | "E-DESUGAR-MALFORMED-DOT-VARIANT" => {
            "Write match arms as `Enum.Variant [when guard] => expr`, separated by commas inside `{ ... }`."
                .to_string()
        }
        "E-DESUGAR-MALFORMED-CONSERVES"
        | "E-DESUGAR-UNKNOWN-CONSERVED-STATE"
        | "E-DESUGAR-OVERFLOW-CONSERVES" => {
            "List declared integer state variables separated by `+` in `spec conserves a + b;` within checked integer bounds."
                .to_string()
        }
        "E-TYP-POLY-RECURSION" => {
            "Keep recursive generic instantiations at invariant type parameters so specialization terminates."
                .to_string()
        }
        _ if code.starts_with("E-GEN-") || code.starts_with("E-TYP-GENERIC-") => {
            "Supply the exact number and types of generic arguments required by the generic function or record signature."
                .to_string()
        }
        _ if code.starts_with("E-EFF-HANDLE-") => {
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
                "E-DESUGAR-SYNTAX"
            } else {
                parsed_code
            };
            (code_str.to_string(), rest[close_bracket + 1..].trim())
        } else {
            ("E-DESUGAR-SYNTAX".to_string(), trimmed)
        }
    } else {
        ("E-DESUGAR-SYNTAX".to_string(), trimmed)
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
        "E-DESUGAR-UNTERMINATED-STRING" | "E-DESUGAR-UNTERMINATED-COMMENT"
    )
}

pub(super) fn is_direct_stage0_error(code: &str) -> bool {
    if is_stage0_lexer_error(code) {
        return false;
    }
    code.starts_with("E-DESUGAR-")
        || code.starts_with("E-GEN-")
        || code.starts_with("E-TYP-GENERIC-")
        || code.starts_with("E-EFF-HANDLE-")
        || matches!(
            code,
            "E-TYP-AMBIGUOUS-VARIANT"
                | "E-TYP-UNKNOWN-VARIANT"
                | "E-TYP-POLY-RECURSION"
                | "E-SYN-PIPE-EMPTY-LHS"
                | "E-SYN-PIPE-EMPTY-RHS"
                | "E-SYN-CLOSURE-UNCLOSED"
                | "E-SYN-SPREAD-UNKNOWN-RECORD"
                | "E-SYN-SPREAD-UNKNOWN-FIELD"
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
    let witness = if d.code.starts_with("E-PAT-") || d.code.starts_with("E-VER-") {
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
