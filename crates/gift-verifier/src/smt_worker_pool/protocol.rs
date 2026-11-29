// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::io::{BufRead, Read};

#[cfg(test)]
use super::types::MAX_SMT_SEXPR_BYTES;
use super::types::{
    MAX_SMT_SEXPR_DEPTH, NamedAssertion, SmtPoolError, SmtSolverKind, SmtWorkerConfig,
};

pub(super) const HANDSHAKE_TOKEN: &str = "GIFT_SMT_READY";
pub(super) const POP_SYNC_TOKEN: &str = "GIFT_POP_OK";

/// Builds the SMT-LIB2 preamble for initializing a persistent session.
pub fn build_session_prelude(cfg: &SmtWorkerConfig) -> String {
    let mut lines = Vec::with_capacity(6);
    lines.push("(set-option :print-success false)".to_owned());
    if cfg.produce_unsat_cores {
        lines.push("(set-option :produce-unsat-cores true)".to_owned());
    }
    if cfg.produce_proofs {
        lines.push("(set-option :produce-proofs true)".to_owned());
    }
    if cfg.solver == SmtSolverKind::Z3 {
        lines.push(format!("(set-option :timeout {})", cfg.timeout_ms));
    }
    lines.push(format!("(set-option :random-seed {})", cfg.random_seed));
    lines.push("(set-logic ALL)".to_owned());
    lines.join("\n")
}

/// Builds an incremental query command sequence strictly bracketed by `(push 1)` / `(check-sat)` / `(pop 1)`.
pub fn build_scoped_query_commands(
    declarations: &[String],
    assertions: &[NamedAssertion],
    cfg: &SmtWorkerConfig,
) -> Vec<String> {
    let mut cmds = Vec::with_capacity(declarations.len() + assertions.len() + 6);
    cmds.push("(push 1)".to_owned());
    for decl in declarations {
        let trimmed = decl.trim();
        if !trimmed.is_empty() {
            cmds.push(trimmed.to_owned());
        }
    }
    for assertion in assertions {
        cmds.push(assertion.to_smtlib2());
    }
    cmds.push("(check-sat)".to_owned());
    if cfg.produce_unsat_cores {
        cmds.push("(get-unsat-core)".to_owned());
    }
    if cfg.produce_proofs {
        cmds.push("(get-proof)".to_owned());
    }
    cmds.push("(pop 1)".to_owned());
    cmds
}

/// Parses the label list `(a1 a2 ...)` returned by SMT-LIB2 `(get-unsat-core)`.
pub fn parse_unsat_core_response(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(trimmed);
    inner
        .split_whitespace()
        .filter(|tok| !tok.is_empty())
        .map(str::to_owned)
        .collect()
}

#[inline]
fn validate_smt_label(label: &str) -> Result<(), SmtPoolError> {
    if label.is_empty() {
        return Err(SmtPoolError::ProtocolError(
            "assertion label must not be empty".to_owned(),
        ));
    }
    for ch in label.chars() {
        if ch.is_whitespace() || matches!(ch, '(' | ')' | '\u{22}' | ';' | '|' | '\0') {
            return Err(SmtPoolError::ProtocolError(format!(
                "invalid character `{ch}` in assertion label `{label}`"
            )));
        }
    }
    Ok(())
}

#[inline]
fn format_smt_context(context: &str, label: Option<&str>) -> String {
    match label {
        Some(lbl) => format!("{context} `{lbl}`"),
        None => context.to_owned(),
    }
}

#[inline]
fn check_forbidden_top_level_head(
    head: &str,
    context: &str,
    label: Option<&str>,
) -> Result<(), SmtPoolError> {
    if matches!(head, "exit" | "echo") {
        let ctx = format_smt_context(context, label);
        return Err(SmtPoolError::ProtocolError(format!(
            "forbidden top-level SMT-LIB2 command `({head}` rejected in {ctx}"
        )));
    }
    Ok(())
}

fn validate_smt_fragment(
    text: &str,
    allow_multiple_top_level: bool,
    context: &str,
    label: Option<&str>,
    max_sexpr_depth: i64,
) -> Result<(), SmtPoolError> {
    if text.contains('\0') {
        let ctx = format_smt_context(context, label);
        return Err(SmtPoolError::ProtocolError(format!(
            "NUL byte rejected in {ctx}"
        )));
    }
    let mut depth: i64 = 0;
    let mut in_string = false;
    let mut prev_escape = false;
    let mut in_comment = false;
    let mut top_level_forms: usize = 0;
    let mut in_top_atom = false;
    let mut awaiting_top_head = false;
    let mut top_head_start: Option<usize> = None;

    for (idx, ch) in text.char_indices() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
            }
            continue;
        }
        if in_string {
            if ch == '\\' && !prev_escape {
                prev_escape = true;
            } else {
                if ch == '\u{22}' && !prev_escape {
                    in_string = false;
                }
                prev_escape = false;
            }
            continue;
        }
        if awaiting_top_head {
            if ch.is_whitespace() {
                if let Some(st) = top_head_start.take() {
                    let head = text.get(st..idx).ok_or_else(|| {
                        let ctx = format_smt_context(context, label);
                        SmtPoolError::ProtocolError(format!("invalid SMT-LIB2 head slice in {ctx}"))
                    })?;
                    check_forbidden_top_level_head(head, context, label)?;
                    awaiting_top_head = false;
                }
            } else if ch == '(' || ch == ')' || ch == ';' || ch == '\u{22}' {
                if let Some(st) = top_head_start.take() {
                    let head = text.get(st..idx).ok_or_else(|| {
                        let ctx = format_smt_context(context, label);
                        SmtPoolError::ProtocolError(format!("invalid SMT-LIB2 head slice in {ctx}"))
                    })?;
                    check_forbidden_top_level_head(head, context, label)?;
                }
                awaiting_top_head = false;
            } else if top_head_start.is_none() {
                top_head_start = Some(idx);
            }
        }

        match ch {
            ';' => {
                in_comment = true;
                in_top_atom = false;
            }
            '\u{22}' => {
                if depth == 0 && !in_top_atom {
                    top_level_forms = top_level_forms.saturating_add(1);
                }
                in_top_atom = false;
                in_string = true;
            }
            '(' => {
                if depth == 0 {
                    top_level_forms = top_level_forms.saturating_add(1);
                    in_top_atom = false;
                    awaiting_top_head = true;
                    top_head_start = None;
                }
                depth += 1;
                if depth > max_sexpr_depth {
                    let ctx = format_smt_context(context, label);
                    return Err(SmtPoolError::ProtocolError(format!(
                        "SMT-LIB2 nesting depth exceeds max_sexpr_depth ({max_sexpr_depth}) in {ctx}"
                    )));
                }
            }
            ')' => {
                depth -= 1;
                if depth < 0 {
                    let ctx = format_smt_context(context, label);
                    return Err(SmtPoolError::ProtocolError(format!(
                        "unbalanced closing parenthesis in {ctx}"
                    )));
                }
            }
            c if c.is_whitespace() => {
                in_top_atom = false;
            }
            _ => {
                if depth == 0 && !in_top_atom {
                    top_level_forms = top_level_forms.saturating_add(1);
                    in_top_atom = true;
                }
            }
        }
    }

    if awaiting_top_head && let Some(st) = top_head_start {
        let head = text.get(st..).ok_or_else(|| {
            let ctx = format_smt_context(context, label);
            SmtPoolError::ProtocolError(format!("invalid SMT-LIB2 head slice in {ctx}"))
        })?;
        check_forbidden_top_level_head(head, context, label)?;
    }
    if in_string {
        let ctx = format_smt_context(context, label);
        return Err(SmtPoolError::ProtocolError(format!(
            "unterminated string literal in {ctx}"
        )));
    }
    if depth != 0 {
        let ctx = format_smt_context(context, label);
        return Err(SmtPoolError::ProtocolError(format!(
            "unbalanced parentheses in {ctx}"
        )));
    }
    if !allow_multiple_top_level && top_level_forms != 1 {
        let ctx = format_smt_context(context, label);
        return Err(SmtPoolError::ProtocolError(format!(
            "expected exactly one balanced SMT-LIB2 term in {ctx}, found {top_level_forms}"
        )));
    }
    Ok(())
}

pub(super) fn validate_smt_inputs(
    declarations: &[String],
    assertions: &[NamedAssertion],
    max_sexpr_depth: i64,
) -> Result<(), SmtPoolError> {
    for decl in declarations {
        let trimmed = decl.trim();
        if !trimmed.is_empty() {
            validate_smt_fragment(trimmed, true, "declaration", None, max_sexpr_depth)?;
        }
    }
    for assertion in assertions {
        validate_smt_label(&assertion.label)?;
        validate_smt_fragment(
            &assertion.expr,
            false,
            "assertion",
            Some(&assertion.label),
            max_sexpr_depth,
        )?;
    }
    Ok(())
}

pub(super) fn validate_external_unsat_core(
    raw_core: &str,
    assertions_non_empty: bool,
) -> Result<Vec<String>, SmtPoolError> {
    let trimmed = raw_core.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || !trimmed.starts_with('(')
        || !trimmed.ends_with(')')
    {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned invalid unsat-core response: {raw_core}"
        )));
    }
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .map(str::trim)
        .unwrap_or("");
    if inner.split_whitespace().next() == Some("error") {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned invalid unsat-core response: {raw_core}"
        )));
    }
    let parsed = parse_unsat_core_response(trimmed);
    if assertions_non_empty && parsed.is_empty() {
        return Err(SmtPoolError::ProtocolError(
            "solver returned empty unsat-core for non-empty assertions".to_owned(),
        ));
    }
    Ok(parsed)
}

pub(super) fn validate_external_proof(raw_proof: &str) -> Result<String, SmtPoolError> {
    let trimmed = raw_proof.trim();
    if trimmed.is_empty()
        || trimmed.contains('\0')
        || !trimmed.starts_with('(')
        || !trimmed.ends_with(')')
    {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned empty or invalid proof response: {raw_proof}"
        )));
    }
    validate_smt_fragment(trimmed, true, "proof response", None, MAX_SMT_SEXPR_DEPTH)?;

    let inner = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .map(str::trim)
        .unwrap_or("");
    if inner.is_empty() {
        return Err(SmtPoolError::ProtocolError(format!(
            "solver returned empty proof list: {raw_proof}"
        )));
    }
    let mut parts = inner.split_whitespace();
    match (parts.next(), parts.next()) {
        (None, _) | (Some("error"), _) => {
            return Err(SmtPoolError::ProtocolError(format!(
                "solver returned empty or error proof response: {raw_proof}"
            )));
        }
        (Some("proof" | "unsat"), None) => {
            return Err(SmtPoolError::ProtocolError(format!(
                "solver returned empty-step proof wrapper: {raw_proof}"
            )));
        }
        _ => {}
    }
    Ok(trimmed.to_owned())
}

/// Reads a single complete, balanced S-expression from a buffered reader using the default byte and depth limits.
#[cfg(test)]
pub(super) fn read_balanced_sexpr<R: BufRead>(reader: &mut R) -> Result<String, SmtPoolError> {
    read_balanced_sexpr_bounded(reader, MAX_SMT_SEXPR_BYTES, MAX_SMT_SEXPR_DEPTH)
}

/// Reads a single complete, balanced S-expression from a buffered reader strictly bounded by `max_sexpr_bytes` and `max_sexpr_depth`.
pub(super) fn read_balanced_sexpr_bounded<R: BufRead>(
    reader: &mut R,
    max_sexpr_bytes: usize,
    max_sexpr_depth: i64,
) -> Result<String, SmtPoolError> {
    if max_sexpr_bytes == 0 {
        return Err(SmtPoolError::InvalidConfig(
            "max_sexpr_bytes must be at least 1".to_owned(),
        ));
    }
    if max_sexpr_depth <= 0 {
        return Err(SmtPoolError::InvalidConfig(
            "max_sexpr_depth must be at least 1".to_owned(),
        ));
    }

    let mut acc = String::with_capacity(128.min(max_sexpr_bytes));
    let mut line = String::with_capacity(128.min(max_sexpr_bytes));
    let mut depth: i64 = 0;
    let mut saw_token = false;
    let mut in_string = false;

    loop {
        let remaining = max_sexpr_bytes.saturating_sub(acc.len());
        if remaining == 0 {
            return Err(SmtPoolError::ProtocolError(format!(
                "SMT-LIB2 response exceeds max_sexpr_bytes ({max_sexpr_bytes})"
            )));
        }

        line.clear();
        let n = Read::take(&mut *reader, (remaining as u64).saturating_add(1))
            .read_line(&mut line)
            .map_err(|e| SmtPoolError::IoFailure(e.to_string()))?;
        if n == 0 {
            if saw_token && depth == 0 && !in_string {
                return Ok(acc.trim().to_owned());
            }
            return Err(SmtPoolError::ProtocolError(
                "unexpected EOF while reading SMT-LIB2 s-expression".to_owned(),
            ));
        }
        if acc.len().saturating_add(n) > max_sexpr_bytes {
            return Err(SmtPoolError::ProtocolError(format!(
                "SMT-LIB2 response exceeds max_sexpr_bytes ({max_sexpr_bytes})"
            )));
        }

        let mut prev_escape = false;
        let mut in_comment = false;
        for ch in line.chars() {
            if in_comment {
                continue;
            }
            if in_string {
                if ch == '\\' && !prev_escape {
                    prev_escape = true;
                } else {
                    if ch == '\u{22}' && !prev_escape {
                        in_string = false;
                    }
                    prev_escape = false;
                }
                continue;
            }
            match ch {
                ';' => {
                    in_comment = true;
                }
                '\u{22}' => {
                    in_string = true;
                    saw_token = true;
                }
                '(' => {
                    depth += 1;
                    if depth > max_sexpr_depth {
                        return Err(SmtPoolError::ProtocolError(format!(
                            "SMT-LIB2 s-expression nesting exceeds max_sexpr_depth ({max_sexpr_depth})"
                        )));
                    }
                    saw_token = true;
                }
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        return Err(SmtPoolError::ProtocolError(
                            "unbalanced closing parenthesis in SMT-LIB2 output".to_owned(),
                        ));
                    }
                }
                c if !c.is_whitespace() => {
                    saw_token = true;
                }
                _ => {}
            }
        }

        acc.push_str(&line);
        if saw_token && depth == 0 && !in_string {
            return Ok(acc.trim().to_owned());
        }
    }
}

/// Reads bytes from a child stream (e.g. stderr) into a buffer strictly capped at `max_bytes`
/// while draining any excess bytes in a fixed stack buffer so the child never deadlocks or OOMs the host.
#[cfg(test)]
pub(super) fn read_bounded_stream<R: Read>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<(Vec<u8>, bool), SmtPoolError> {
    let mut out = Vec::with_capacity(max_bytes.min(4096));
    let mut truncated = false;
    let mut chunk = [0u8; 4096];
    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| SmtPoolError::IoFailure(e.to_string()))?;
        if n == 0 {
            break;
        }
        if out.len() < max_bytes {
            let remaining = max_bytes - out.len();
            let take = n.min(remaining);
            out.extend_from_slice(&chunk[..take]);
            if n > take {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }
    Ok((out, truncated))
}
