//! @spec(SPEC-M2)
//! Exhaustive Stage 1 -> 2 diagnostic classification, fix hints, and proof-level witness helpers.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use crate::cross_module_linker::{ExportedSymbol, LinkError};
use crate::error_recovering_cst::CstError;
use crate::{FrontendDiag, Span};

use super::{ResolvedUnit, SourceFile, SpineDiagnostic};

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_EXPECTED_EXPR, ERR_E_SYN_EXPECTED_IDENT, ERR_E_SYN_EXPECTED_TYPE,
    ERR_E_SYN_NO_AT_ATTR, ERR_E_SYN_UNEXPECTED_TOKEN,
};

const ERR_E_LEX_INT_OVERFLOW: &str = "E-LEX-INT-OVERFLOW";
const ERR_E_LEX_INVALID_ESCAPE: &str = "E-LEX-INVALID-ESCAPE";
const ERR_E_LEX_UNEXPECTED_CHAR: &str = "E-LEX-UNEXPECTED-CHAR";
const ERR_E_LEX_UNTERMINATED_COMMENT: &str = "E-LEX-UNTERMINATED-COMMENT";
const ERR_E_LEX_UNTERMINATED_STRING: &str = "E-LEX-UNTERMINATED-STRING";
const ERR_E_PKG_AMBIGUOUS_IMPORT: &str = "E-PKG-AMBIGUOUS-IMPORT";
const ERR_E_PKG_CYCLE: &str = "E-PKG-CYCLE";
const ERR_E_PKG_DUPLICATE_MODULE: &str = "E-PKG-DUPLICATE-MODULE";
const ERR_E_PKG_PRIVATE_ACCESS: &str = "E-PKG-PRIVATE-ACCESS";
const ERR_E_PKG_UNRESOLVED_MODULE: &str = "E-PKG-UNRESOLVED-MODULE";
const ERR_E_PKG_UNRESOLVED_SYMBOL: &str = "E-PKG-UNRESOLVED-SYMBOL";
const ERR_E_SYN_CST_RECOVERY: &str = "E-SYN-CST-RECOVERY";
const ERR_E_SYN_EXPECTED_SEMI: &str = "E-SYN-EXPECTED-SEMI";
const ERR_E_SYN_INVALID_ESCAPE: &str = "E-SYN-INVALID-ESCAPE";
const ERR_E_SYN_RESERVED_KEYWORD: &str = "E-SYN-RESERVED-KEYWORD";
const ERR_E_SYN_TOP_LEVEL: &str = "E-SYN-TOP-LEVEL";
const ERR_E_SYN_UNEXPECTED_CHAR: &str = "E-SYN-UNEXPECTED-CHAR";
const ERR_E_SYN_UNEXPECTED_EOF: &str = "E-SYN-UNEXPECTED-EOF";
const ERR_E_SYN_UNTERMINATED_COMMENT: &str = "E-SYN-UNTERMINATED-COMMENT";
const ERR_E_SYN_UNTERMINATED_STRING: &str = "E-SYN-UNTERMINATED-STRING";

// ============================================================================
// Exhaustive Stage 1 -> 2 Diagnostic Classification & Fix Hints (Zero Catch-Alls)
// ============================================================================

/// Exhaustive taxonomy of every Stage 1-2 syntax and cross-module package error
/// handled by the spine, eliminating generic `_ =>` fix-hint fallbacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage1DiagKind {
    SynNoAtAttr,
    SynUnexpectedToken,
    SynUnterminatedString,
    SynUnterminatedComment,
    SynInvalidEscape,
    SynUnexpectedChar,
    SynIntOverflow,
    SynUnexpectedEof,
    SynExpectedSemi,
    SynExpectedIdent,
    SynTopLevel,
    SynExpectedExpr,
    SynExpectedType,
    SynReservedKeyword,
    SynCstRecovery,
    PkgCycle,
    PkgUnresolvedModule,
    PkgUnresolvedSymbol,
    PkgPrivateAccess,
    PkgAmbiguousImport,
    PkgDuplicateModule,
}

impl Stage1DiagKind {
    const fn rule_description(self) -> &'static str {
        match self {
            Self::SynNoAtAttr => {
                "Gift v1.0 enforces zero-`@` declarative syntax; attributes and annotations must use keyword forms"
            }
            Self::SynUnexpectedToken => {
                "LL(1)/Pratt grammar requires a valid token in the current production"
            }
            Self::SynUnterminatedString => {
                "Every string or character literal must be closed with a matching quote before end of file"
            }
            Self::SynUnterminatedComment => {
                "Every nested `/* ... */` block comment must have balanced closing delimiters"
            }
            Self::SynInvalidEscape => {
                "String escapes must be valid Gift escape sequences (`\\n`, `\\r`, `\\t`, `\\\\`, `\\\"`)"
            }
            Self::SynUnexpectedChar => {
                "Source tokens may only contain legal Gift lexical characters"
            }
            Self::SynIntOverflow => "Integer literals must fit within signed 64-bit (`i64`) bounds",
            Self::SynUnexpectedEof => {
                "Every declaration, parameter list, and brace-delimited block must terminate before EOF"
            }
            Self::SynExpectedSemi => {
                "Module headers, `use` imports, type declarations, and statements require a trailing `;`"
            }
            Self::SynExpectedIdent => {
                "Declarations, module segments, and bindings require a valid identifier"
            }
            Self::SynTopLevel => {
                "Top-level items must begin with `module`, `use`, `pub`, `fn`, `type`, `effect`, or `design`"
            }
            Self::SynExpectedExpr => {
                "Expression position requires a literal, identifier, call, `if`, `match`, or block expression"
            }
            Self::SynExpectedType => {
                "Type annotation position requires a concrete Gift type (`Int`, `Bool`, `Str`, record, or enum)"
            }
            Self::SynReservedKeyword => {
                "Reserved Gift keywords cannot be used as user-defined identifiers"
            }
            Self::SynCstRecovery => {
                "Lossless CST parser synchronized past a malformed construct to recover remaining declarations"
            }
            Self::PkgCycle => {
                "Workspace module import graph must form a strictly acyclic DAG (Kahn topological invariant)"
            }
            Self::PkgUnresolvedModule => {
                "Every non-`std` imported module path must match a `module <path>;` declaration in the workspace"
            }
            Self::PkgUnresolvedSymbol => {
                "Every qualified import or reference must resolve to an existing symbol in the target module"
            }
            Self::PkgPrivateAccess => {
                "Cross-module access must satisfy the 3-tier visibility lattice (`Private < PubPkg < Pub`)"
            }
            Self::PkgAmbiguousImport => {
                "Every unqualified symbol in a module scope must bind to a unique declaration"
            }
            Self::PkgDuplicateModule => {
                "Each canonical module path must be declared by at most one `.gift` source file"
            }
        }
    }
}

/// Produces a specific, actionable fix hint for every `Stage1DiagKind` variant
/// via an exhaustive `match` (zero `_ =>` fallback).
pub(super) fn fix_hint_for_kind(kind: Stage1DiagKind, context: &str) -> String {
    match kind {
        Stage1DiagKind::SynNoAtAttr => {
            format!(
                "Remove the forbidden `@` attribute syntax ({context}); Gift v1.0 enforces zero-`@` declarative syntax (use plain `fn`, `design`, `spec`, or `with <Effect>` clauses instead)."
            )
        }
        Stage1DiagKind::SynUnexpectedToken => {
            format!(
                "Replace or remove the unexpected token ({context}) so it matches the expected Gift v1.0 declaration or expression grammar."
            )
        }
        Stage1DiagKind::SynUnterminatedString => {
            format!(
                "Add the missing closing quote `\"` to terminate the string literal ({context}) on the same or intended line."
            )
        }
        Stage1DiagKind::SynUnterminatedComment => {
            format!(
                "Close every nested `/*` block comment with a matching `*/` delimiter ({context})."
            )
        }
        Stage1DiagKind::SynInvalidEscape => {
            format!(
                "Replace the invalid escape sequence ({context}) with a supported escape (`\\n`, `\\r`, `\\t`, `\\\\`, or `\\\"`)."
            )
        }
        Stage1DiagKind::SynUnexpectedChar => {
            format!(
                "Remove or replace the illegal lexical character ({context}) with valid Gift v1.0 syntax."
            )
        }
        Stage1DiagKind::SynIntOverflow => {
            format!(
                "Reduce the integer literal ({context}) so it fits within 64-bit signed integer (`i64`) bounds, or use a `Decimal` literal."
            )
        }
        Stage1DiagKind::SynUnexpectedEof => {
            format!(
                "Complete the truncated declaration and close any open `(`, `{{`, or `[` delimiters before end of file ({context})."
            )
        }
        Stage1DiagKind::SynExpectedSemi => {
            format!("Insert a terminating `;` after the declaration or statement ({context}).")
        }
        Stage1DiagKind::SynExpectedIdent => {
            format!(
                "Provide a valid Gift identifier (starting with an ASCII letter or `_`) at {context}."
            )
        }
        Stage1DiagKind::SynTopLevel => {
            format!(
                "Start top-level items with `module`, `use`, `pub`, `fn`, `type`, `effect`, or `design` ({context})."
            )
        }
        Stage1DiagKind::SynExpectedExpr => {
            format!(
                "Supply a valid Gift expression (literal, variable, call, `if`, `match`, or block) at {context}."
            )
        }
        Stage1DiagKind::SynExpectedType => {
            format!(
                "Supply a valid Gift type annotation (such as `Int`, `Bool`, `Str`, or a declared `type`) at {context}."
            )
        }
        Stage1DiagKind::SynReservedKeyword => {
            format!(
                "Rename the identifier ({context}) so it does not collide with a reserved Gift v1.0 keyword."
            )
        }
        Stage1DiagKind::SynCstRecovery => {
            format!(
                "Repair the malformed declaration around {context} (check missing `;`, matching `{{ ... }}` braces, and parameter/return types)."
            )
        }
        Stage1DiagKind::PkgCycle => {
            format!(
                "Break the cyclic `use` dependency ({context}) by extracting shared types or functions into a lower-level leaf module so the workspace forms an acyclic DAG."
            )
        }
        Stage1DiagKind::PkgUnresolvedModule => {
            format!(
                "Add a `.gift` source file declaring `module {context};` to the workspace, or correct the `use` module path."
            )
        }
        Stage1DiagKind::PkgUnresolvedSymbol => {
            format!(
                "Declare and export the missing symbol ({context}) in the target module, or update the import/call to match an exported symbol."
            )
        }
        Stage1DiagKind::PkgPrivateAccess => {
            format!(
                "Promote the target declaration ({context}) to `pub` (or `pub(pkg)` within the same package) to satisfy the visibility lattice."
            )
        }
        Stage1DiagKind::PkgAmbiguousImport => {
            format!(
                "Disambiguate the conflicting bindings ({context}) by removing the duplicate import, using a qualified module call, or renaming one declaration."
            )
        }
        Stage1DiagKind::PkgDuplicateModule => {
            format!(
                "Rename one of the conflicting `module` declarations ({context}) so every `.gift` file maps to a unique module path."
            )
        }
    }
}

fn classify_frontend_code(code: &str, message: &str) -> (Stage1DiagKind, String) {
    match code {
        ERR_E_SYN_NO_AT_ATTR => (
            Stage1DiagKind::SynNoAtAttr,
            ERR_E_SYN_NO_AT_ATTR.to_string(),
        ),
        ERR_E_SYN_UNEXPECTED_TOKEN => (
            Stage1DiagKind::SynUnexpectedToken,
            ERR_E_SYN_UNEXPECTED_TOKEN.to_string(),
        ),
        ERR_E_SYN_UNTERMINATED_STRING | ERR_E_LEX_UNTERMINATED_STRING => (
            Stage1DiagKind::SynUnterminatedString,
            ERR_E_SYN_UNTERMINATED_STRING.to_string(),
        ),
        ERR_E_SYN_UNTERMINATED_COMMENT | ERR_E_LEX_UNTERMINATED_COMMENT => (
            Stage1DiagKind::SynUnterminatedComment,
            ERR_E_SYN_UNTERMINATED_COMMENT.to_string(),
        ),
        ERR_E_SYN_INVALID_ESCAPE | ERR_E_LEX_INVALID_ESCAPE => (
            Stage1DiagKind::SynInvalidEscape,
            ERR_E_SYN_INVALID_ESCAPE.to_string(),
        ),
        ERR_E_SYN_UNEXPECTED_CHAR | ERR_E_LEX_UNEXPECTED_CHAR => (
            Stage1DiagKind::SynUnexpectedChar,
            ERR_E_SYN_UNEXPECTED_CHAR.to_string(),
        ),
        ERR_E_LEX_INT_OVERFLOW => (
            Stage1DiagKind::SynIntOverflow,
            ERR_E_LEX_INT_OVERFLOW.to_string(),
        ),
        ERR_E_SYN_UNEXPECTED_EOF => (
            Stage1DiagKind::SynUnexpectedEof,
            ERR_E_SYN_UNEXPECTED_EOF.to_string(),
        ),
        ERR_E_SYN_EXPECTED_SEMI => (
            Stage1DiagKind::SynExpectedSemi,
            ERR_E_SYN_EXPECTED_SEMI.to_string(),
        ),
        ERR_E_SYN_EXPECTED_IDENT => (
            Stage1DiagKind::SynExpectedIdent,
            ERR_E_SYN_EXPECTED_IDENT.to_string(),
        ),
        ERR_E_SYN_TOP_LEVEL => (Stage1DiagKind::SynTopLevel, ERR_E_SYN_TOP_LEVEL.to_string()),
        ERR_E_SYN_EXPECTED_EXPR => (
            Stage1DiagKind::SynExpectedExpr,
            ERR_E_SYN_EXPECTED_EXPR.to_string(),
        ),
        ERR_E_SYN_EXPECTED_TYPE => (
            Stage1DiagKind::SynExpectedType,
            ERR_E_SYN_EXPECTED_TYPE.to_string(),
        ),
        ERR_E_SYN_RESERVED_KEYWORD => (
            Stage1DiagKind::SynReservedKeyword,
            ERR_E_SYN_RESERVED_KEYWORD.to_string(),
        ),
        ERR_E_PKG_CYCLE => (Stage1DiagKind::PkgCycle, ERR_E_PKG_CYCLE.to_string()),
        ERR_E_PKG_UNRESOLVED_MODULE => (
            Stage1DiagKind::PkgUnresolvedModule,
            ERR_E_PKG_UNRESOLVED_MODULE.to_string(),
        ),
        ERR_E_PKG_UNRESOLVED_SYMBOL => (
            Stage1DiagKind::PkgUnresolvedSymbol,
            ERR_E_PKG_UNRESOLVED_SYMBOL.to_string(),
        ),
        ERR_E_PKG_PRIVATE_ACCESS => (
            Stage1DiagKind::PkgPrivateAccess,
            ERR_E_PKG_PRIVATE_ACCESS.to_string(),
        ),
        ERR_E_PKG_AMBIGUOUS_IMPORT => (
            Stage1DiagKind::PkgAmbiguousImport,
            ERR_E_PKG_AMBIGUOUS_IMPORT.to_string(),
        ),
        ERR_E_PKG_DUPLICATE_MODULE => (
            Stage1DiagKind::PkgDuplicateModule,
            ERR_E_PKG_DUPLICATE_MODULE.to_string(),
        ),
        other => {
            let kind = if message.contains("'@'") || message.contains("attribute") {
                Stage1DiagKind::SynNoAtAttr
            } else if message.contains("unterminated string") {
                Stage1DiagKind::SynUnterminatedString
            } else if message.contains("unterminated") && message.contains("comment") {
                Stage1DiagKind::SynUnterminatedComment
            } else if message.contains("';'") {
                Stage1DiagKind::SynExpectedSemi
            } else if message.contains("EOF") || message.contains("end of file") {
                Stage1DiagKind::SynUnexpectedEof
            } else {
                Stage1DiagKind::SynUnexpectedToken
            };
            (kind, other.to_string())
        }
    }
}

fn classify_cst_error(err: &CstError) -> (Stage1DiagKind, &'static str) {
    let msg = err.message.as_str();
    if msg.starts_with(ERR_E_SYN_NO_AT_ATTR) || msg.contains("'@'") {
        (Stage1DiagKind::SynNoAtAttr, ERR_E_SYN_NO_AT_ATTR)
    } else if msg.contains("unterminated string") || msg.contains("unterminated character") {
        (
            Stage1DiagKind::SynUnterminatedString,
            ERR_E_SYN_UNTERMINATED_STRING,
        )
    } else if msg.contains("unterminated") && msg.contains("comment") {
        (
            Stage1DiagKind::SynUnterminatedComment,
            ERR_E_SYN_UNTERMINATED_COMMENT,
        )
    } else if msg.contains("unexpected character") {
        (Stage1DiagKind::SynUnexpectedChar, ERR_E_SYN_UNEXPECTED_CHAR)
    } else if msg.contains("';'") {
        (Stage1DiagKind::SynExpectedSemi, ERR_E_SYN_EXPECTED_SEMI)
    } else if msg.contains("'}'") || msg.contains("EOF") || msg.contains("unclosed") {
        (Stage1DiagKind::SynUnexpectedEof, ERR_E_SYN_UNEXPECTED_EOF)
    } else if msg.contains("unexpected token") {
        (
            Stage1DiagKind::SynUnexpectedToken,
            ERR_E_SYN_UNEXPECTED_TOKEN,
        )
    } else {
        (Stage1DiagKind::SynCstRecovery, ERR_E_SYN_CST_RECOVERY)
    }
}

// ============================================================================
// Diagnostic Conversion & Proof-Level Witness Helpers
// ============================================================================

fn byte_offset_to_line_col(src: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn source_line_snippet(src: &str, target_line: usize) -> Option<String> {
    if target_line == 0 {
        return None;
    }
    src.lines()
        .nth(target_line - 1)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn floor_char_boundary(src: &str, mut idx: usize) -> usize {
    idx = idx.min(src.len());
    while idx > 0 && !src.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_char_boundary(src: &str, mut idx: usize) -> usize {
    idx = idx.min(src.len());
    while idx < src.len() && !src.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn safe_source_slice(src: &str, start_byte: usize, end_byte: usize) -> Option<String> {
    let s = floor_char_boundary(src, start_byte);
    let e = ceil_char_boundary(src, end_byte.max(s));
    if s < e && e <= src.len() {
        let snippet = src[s..e].trim();
        if !snippet.is_empty() {
            return Some(snippet.to_string());
        }
    }
    None
}

fn extract_at_attribute_snippet(src: &str, start_byte: usize) -> Option<String> {
    let s = floor_char_boundary(src, start_byte);
    let rest = src.get(s..)?;
    if !rest.starts_with('@') {
        return None;
    }
    let mut end_rel = 1usize;
    let mut in_parens = false;
    for (rel, ch) in rest[1..].char_indices() {
        if ch == '\n' || ch == '\r' {
            break;
        }
        if ch == '(' {
            in_parens = true;
            end_rel = 1 + rel + ch.len_utf8();
        } else if ch == ')' && in_parens {
            end_rel = 1 + rel + ch.len_utf8();
            break;
        } else if in_parens || ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
            end_rel = 1 + rel + ch.len_utf8();
        } else {
            break;
        }
    }
    Some(rest[..end_rel].to_string())
}

fn extract_syntax_witness(
    src: &str,
    start_byte: usize,
    end_byte: usize,
    line: usize,
    col: usize,
    kind: Stage1DiagKind,
) -> String {
    if kind == Stage1DiagKind::SynNoAtAttr
        && let Some(attr) = extract_at_attribute_snippet(src, start_byte)
    {
        if let Some(line_snip) = source_line_snippet(src, line)
            && line_snip != attr
        {
            return format!(
                "offending attribute `{attr}` at line {line}, col {col} in `{line_snip}`"
            );
        }
        return format!("offending attribute `{attr}` at line {line}, col {col}");
    }

    if kind == Stage1DiagKind::SynUnterminatedString {
        let s = floor_char_boundary(src, start_byte);
        if let Some(rest) = src.get(s..) {
            let line_rest = rest.lines().next().unwrap_or(rest).trim();
            if !line_rest.is_empty() {
                return format!(
                    "unterminated string literal `{line_rest}` at line {line}, col {col}"
                );
            }
        }
    }

    if let Some(tok) = safe_source_slice(src, start_byte, end_byte) {
        if let Some(line_snip) = source_line_snippet(src, line)
            && line_snip != tok
        {
            return format!("token `{tok}` at line {line}, col {col} in `{line_snip}`");
        }
        return format!("token `{tok}` at line {line}, col {col}");
    }

    if let Some(line_snip) = source_line_snippet(src, line) {
        return format!("source `{line_snip}` at line {line}, col {col}");
    }

    format!("<EOF at line {line}, col {col}>")
}

pub(super) fn cst_error_to_diagnostic(
    file: &SourceFile,
    err: &CstError,
    recovered_symbols: &[String],
) -> SpineDiagnostic {
    let (line, col) = byte_offset_to_line_col(&file.content, err.start_byte);
    let (kind, code) = classify_cst_error(err);
    let witness_text =
        extract_syntax_witness(&file.content, err.start_byte, err.end_byte, line, col, kind);

    let mut derivation = vec![
        format!(
            "Stage 1 lossless error-recovering CST analysis on `{}`",
            file.path
        ),
        format!(
            "classified as `{code}` at {}:{line}:{col} (bytes {}..{})",
            file.path, err.start_byte, err.end_byte
        ),
        format!("grammar rule: {}", kind.rule_description()),
    ];
    if !recovered_symbols.is_empty() {
        derivation.push(format!(
            "recovered symbols after sync-point recovery: {}",
            recovered_symbols.join(", ")
        ));
    }

    let fix_hint = fix_hint_for_kind(kind, &witness_text);

    SpineDiagnostic {
        code: code.to_string(),
        stage: "stage1_cst".to_string(),
        file: file.path.clone(),
        line,
        col,
        message: err.message.clone(),
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

pub(super) fn frontend_diag_to_spine(file: &SourceFile, diag: &FrontendDiag) -> SpineDiagnostic {
    let line = diag.span.line.max(1);
    let col = diag.span.col.max(1);
    let (kind, canonical_code) = classify_frontend_code(&diag.code, &diag.message);
    let witness_text = extract_syntax_witness(
        &file.content,
        diag.span.start,
        diag.span.end,
        line,
        col,
        kind,
    );
    let fix_hint = fix_hint_for_kind(kind, &witness_text);

    let mut derivation = vec![
        format!("Stage 1 strict Pratt parser on `{}`", file.path),
        format!(
            "failed with `{canonical_code}` at {}:{line}:{col} (bytes {}..{})",
            file.path, diag.span.start, diag.span.end
        ),
        format!("grammar rule: {}", kind.rule_description()),
    ];
    if canonical_code != diag.code {
        derivation.push(format!(
            "normalized from raw lexer diagnostic `{}`",
            diag.code
        ));
    }

    SpineDiagnostic {
        code: canonical_code,
        stage: "stage1_parse".to_string(),
        file: file.path.clone(),
        line,
        col,
        message: diag.message.clone(),
        derivation,
        witness: Some(witness_text),
        fix_hint,
    }
}

pub(super) fn format_cycle_files(
    cycle: &[String],
    units: &BTreeMap<String, ResolvedUnit>,
) -> String {
    let files: Vec<String> = cycle
        .iter()
        .map(|m| {
            let file = units
                .get(m)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            format!("{m} ({file})")
        })
        .collect();
    files.join(" -> ")
}

fn format_module_exports_summary(
    module_name: &str,
    exported_by_module: &BTreeMap<String, Vec<ExportedSymbol>>,
) -> String {
    match exported_by_module.get(module_name) {
        Some(syms) if !syms.is_empty() => syms
            .iter()
            .map(|s| format!("{} {} {}", s.visibility, s.kind, s.name))
            .collect::<Vec<_>>()
            .join(", "),
        _ => "<none>".to_string(),
    }
}

pub(super) fn link_error_to_diagnostic(
    err: &LinkError,
    units: &BTreeMap<String, ResolvedUnit>,
    exported_by_module: &BTreeMap<String, Vec<ExportedSymbol>>,
) -> SpineDiagnostic {
    let available_modules = if units.is_empty() {
        "<none>".to_string()
    } else {
        units
            .iter()
            .map(|(m, u)| format!("{m} ({})", u.file))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let (file, span, derivation, witness, fix_hint) = match err {
        LinkError::UnresolvedModule {
            from_module,
            target_module,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            (
                f,
                s,
                vec![
                    format!("Stage 1->2 cross-module import resolution for `{from_module}`"),
                    format!("import directive targets module `{target_module}`"),
                    format!(
                        "workspace module registry check failed; available modules: [{available_modules}]"
                    ),
                ],
                Some(format!(
                    "unresolved import `use {target_module};` in `{from_module}` (available modules: {available_modules})"
                )),
                fix_hint_for_kind(Stage1DiagKind::PkgUnresolvedModule, target_module),
            )
        }
        LinkError::UnresolvedSymbol {
            from_module,
            target_module,
            symbol,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            let target_file = units
                .get(target_module)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            let target_exports = format_module_exports_summary(target_module, exported_by_module);
            (
                f,
                s,
                vec![
                    format!(
                        "Stage 1->2 cross-module symbol lookup from `{from_module}` into `{target_module}` ({target_file})"
                    ),
                    format!("symbol `{symbol}` has no binding in `{target_module}`"),
                    format!("declared symbols in `{target_module}`: [{target_exports}]"),
                ],
                Some(format!(
                    "missing symbol `{target_module}::{symbol}` (candidates in `{target_file}`: [{target_exports}])"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgUnresolvedSymbol,
                    &format!("{target_module}::{symbol}"),
                ),
            )
        }
        LinkError::PrivateAccessViolation {
            from_module,
            from_pkg,
            target_module,
            target_pkg,
            symbol,
            visibility,
        } => {
            let (f, s) = find_use_span(units, from_module, target_module);
            let target_file = units
                .get(target_module)
                .map(|u| u.file.as_str())
                .unwrap_or("<workspace>");
            (
                f,
                s,
                vec![
                    "Stage 1->2 visibility lattice check (`Private < PubPkg < Pub`)".to_string(),
                    format!(
                        "caller `{from_module}` (pkg `{from_pkg}`) accessed `{target_module}::{symbol}`"
                    ),
                    format!(
                        "target `{target_module}::{symbol}` in `{target_file}` has visibility `{visibility}` (pkg `{target_pkg}`)"
                    ),
                    format!(
                        "lattice predicate `{visibility}.is_accessible_from({target_module}, {target_pkg}, {from_module}, {from_pkg})` = false"
                    ),
                ],
                Some(format!(
                    "visibility counterexample: `{from_module}` (pkg `{from_pkg}`) -> `{visibility} {target_module}::{symbol}` (defined in `{target_file}`, pkg `{target_pkg}`)"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgPrivateAccess,
                    &format!("{target_module}::{symbol}"),
                ),
            )
        }
        LinkError::AmbiguousImport {
            module,
            symbol,
            candidates,
        } => {
            let (f, s) = module_header_span(units, module);
            let candidate_locations: Vec<String> = candidates
                .iter()
                .map(|cand| {
                    let cand_file = units
                        .get(cand)
                        .map(|u| u.file.as_str())
                        .unwrap_or("<workspace>");
                    format!("{cand}::{symbol} ({cand_file})")
                })
                .collect();
            let joined_locations = candidate_locations.join(" | ");
            (
                f,
                s,
                vec![
                    format!("Stage 1->2 unqualified symbol binding check in module `{module}`"),
                    format!(
                        "symbol `{symbol}` resolves to {} conflicting declarations",
                        candidates.len()
                    ),
                    format!("candidate symbol locations: {joined_locations}"),
                ],
                Some(format!(
                    "ambiguous symbol `{symbol}` in `{module}`: {joined_locations}"
                )),
                fix_hint_for_kind(
                    Stage1DiagKind::PkgAmbiguousImport,
                    &format!("`{symbol}` from {joined_locations}"),
                ),
            )
        }
        LinkError::CyclicDependency { cycle } => {
            let first_mod = cycle.first().map(String::as_str).unwrap_or("");
            let (f, s) = module_header_span(units, first_mod);
            let cycle_path = cycle.join(" -> ");
            let cycle_files = format_cycle_files(cycle, units);
            (
                f,
                s,
                vec![
                    "Stage 1->2 Kahn topological sort over workspace dependency DAG".to_string(),
                    format!(
                        "acyclic invariant violated: back-edge closes cycle of {} hop(s)",
                        cycle.len().saturating_sub(1)
                    ),
                    format!("exact cycle path: {cycle_path}"),
                    format!("participating files: {cycle_files}"),
                ],
                Some(cycle_path.clone()),
                fix_hint_for_kind(Stage1DiagKind::PkgCycle, &cycle_path),
            )
        }
    };

    SpineDiagnostic {
        code: err.code().to_string(),
        stage: "stage1_link".to_string(),
        file,
        line: span.line.max(1),
        col: span.col.max(1),
        message: err.to_string(),
        derivation,
        witness,
        fix_hint,
    }
}

pub(super) fn module_header_span(
    units: &BTreeMap<String, ResolvedUnit>,
    module_name: &str,
) -> (String, Span) {
    if let Some(unit) = units.get(module_name) {
        let span = unit
            .program
            .module
            .as_ref()
            .map(|m| m.span)
            .unwrap_or_else(Span::zero);
        (unit.file.clone(), span)
    } else {
        ("<workspace>".to_string(), Span::zero())
    }
}

fn find_use_span(
    units: &BTreeMap<String, ResolvedUnit>,
    from_module: &str,
    target_module: &str,
) -> (String, Span) {
    if let Some(unit) = units.get(from_module) {
        for use_decl in &unit.program.uses {
            let full = use_decl.path.join(".");
            if full == target_module || full.starts_with(&format!("{target_module}.")) {
                return (unit.file.clone(), use_decl.span);
            }
        }
        let span = unit
            .program
            .module
            .as_ref()
            .map(|m| m.span)
            .unwrap_or_else(Span::zero);
        (unit.file.clone(), span)
    } else {
        ("<workspace>".to_string(), Span::zero())
    }
}
