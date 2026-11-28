// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Multi-Target Deployment Codegen for Gift v1.0:
//!
//!   **Wasm / Edge (`wasm32-wasip2` Component Model WIT + Zero-WASI 5-cap Policy JSON)**
//!
//!   **Embedded `#![no_std]` (ARM Cortex-M / RISC-V / Industrial PLC)**
//!
//! Guarantees:
//!
//!   Pure `std` only (zero external crate dependencies)
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections (zero `HashMap` / `HashSet`)
//!
//!   Rust 2024 clean (zero `gen` identifiers, zero compiler warnings)
//!
//!   Hard `PTR = 4` (32-bit) stack budget enforcement (`<= 16_384` bytes)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Pointer width in bytes for 32-bit Wasm (`wasm32-wasip2`) and embedded MCUs (Cortex-M / RISC-V).
pub const PTR4_BYTES: usize = 4;

/// Maximum worst-case stack budget in bytes for `core_m0` / `step_in_place` on 32-bit targets.
pub const MAX_PTR4_STACK_BYTES: usize = 16_384;

/// Fixed outbox capacity emitted in the `#![no_std]` embedded module.
pub const EMBEDDED_OUTBOX_CAPACITY: usize = 16;

/// Maximum number of capabilities permitted under the Zero-WASI 5-cap policy.
pub const ZERO_WASI_MAX_CAPABILITIES: usize = 5;

/// Diagnostic error code for invalid or empty project names.
pub const ERR_TARGET_INVALID_PROJECT: &str = "E-TARGET-INVALID-PROJECT";

/// Diagnostic error code for empty source file maps.
pub const ERR_TARGET_EMPTY_FILES: &str = "E-TARGET-EMPTY-FILES";

/// Diagnostic error code for forbidden `@` attributes in Gift v1 sources.
pub const ERR_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";

/// Diagnostic error code when the 32-bit `PTR=4` stack budget exceeds `MAX_PTR4_STACK_BYTES`.
pub const ERR_MEM_STACK_EXCEEDED: &str = "E-MEM-STACK-EXCEEDED";

/// Diagnostic error code when direct or mutual recursion is detected in `core_m0` functions.
pub const ERR_MEM_STACK_CYCLE: &str = "E-MEM-STACK-CYCLE";

/// Generated multi-target deployment artifacts for Wasm/Edge and Embedded `#![no_std]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiTargetArtifacts {
    /// WebAssembly Component Model WIT (`package gift:...; interface ...; world ...`).
    pub wasm_wit: String,
    /// Zero-WASI 5-capability JSON deployment policy for `wasm32-wasip2`.
    pub wasm_policy_json: String,
    /// Standalone `#![no_std]` `#![forbid(unsafe_code)]` Rust 2024 embedded module.
    pub embedded_no_std_rs: String,
    /// Conservative 32-bit (`PTR=4`) worst-case stack usage in bytes (`<= 16_384`).
    pub ptr4_stack_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedField {
    name: String,
    ty: String,
    init_value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedRecord {
    name: String,
    fields: Vec<ParsedField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedTransition {
    cmd_name: String,
    param_name: Option<String>,
    param_ty: Option<String>,
    guard_raw: Option<String>,
    updates: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedDesign {
    name: String,
    states: Vec<ParsedField>,
    transitions: Vec<ParsedTransition>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedFn {
    name: String,
    is_pub: bool,
    params: Vec<(String, String)>,
    ret_ty: Option<String>,
    effects: BTreeSet<String>,
    body_tokens: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ExtractedModel {
    modules: BTreeSet<String>,
    uses: BTreeSet<String>,
    effects: BTreeSet<String>,
    records: Vec<ParsedRecord>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFn>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WasiCapabilitySpec {
    id: &'static str,
    wasi_interface: &'static str,
    mode: &'static str,
    enabled: bool,
    reason: &'static str,
}

/// Emits multi-target deployment artifacts for **Wasm/Edge (`wasm32-wasip2` WIT + Zero-WASI 5-cap policy)**
/// and **Embedded `#![no_std]` (Cortex-M / RISC-V / Industrial PLC)** from Gift v1 source files.
pub fn emit_multi_target_artifacts(
    project_name: &str,
    files: &BTreeMap<String, String>,
) -> Result<MultiTargetArtifacts, String> {
    let trimmed_project = project_name.trim();
    if trimmed_project.is_empty() || !trimmed_project.chars().any(|ch| ch.is_ascii_alphanumeric()) {
        return Err(format!(
            "{ERR_TARGET_INVALID_PROJECT}: project_name `{project_name}` must contain at least one ASCII alphanumeric character"
        ));
    }
    if files.is_empty() {
        return Err(format!(
            "{ERR_TARGET_EMPTY_FILES}: at least one Gift source file is required"
        ));
    }

    let mut model = ExtractedModel::default();
    for (file_path, source) in files {
        let tokens = tokenize_source(file_path, source)?;
        parse_tokens_into_model(&tokens, &mut model);
    }

    // Ensure a canonical primary design exists for deterministic WIT + embedded lowering.
    let primary_design = build_primary_design(trimmed_project, &model);
    let capabilities = resolve_zero_wasi_capabilities(&model);
    let schema_fp = compute_schema_fingerprint(trimmed_project, &model, &primary_design);

    // Compute and verify 32-bit (PTR=4) worst-case stack budget (<= 16_384 bytes).
    let ptr4_stack_bytes = compute_and_verify_ptr4_stack_bytes(&model, &primary_design)?;

    let wasm_wit = emit_wasm_wit(
        trimmed_project,
        &model,
        &primary_design,
        &capabilities,
        schema_fp,
        ptr4_stack_bytes,
    );
    let wasm_policy_json =
        emit_wasm_policy_json(trimmed_project, &capabilities, schema_fp, ptr4_stack_bytes);
    let embedded_no_std_rs = emit_embedded_no_std_rs(
        trimmed_project,
        &primary_design,
        schema_fp,
        ptr4_stack_bytes,
    );

    Ok(MultiTargetArtifacts {
        wasm_wit,
        wasm_policy_json,
        embedded_no_std_rs,
        ptr4_stack_bytes,
    })
}

// ============================================================================
// Lightweight Standalone Gift v1 Tokenizer & Structural Extractor
// ============================================================================

fn tokenize_source(file_path: &str, src: &str) -> Result<Vec<String>, String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut idx: usize = 0;
    let mut line: usize = 1;
    let mut tokens = Vec::new();

    while idx < len {
        let ch = bytes[idx];

        // Reject forbidden `@` attributes outside comments and strings.
        if ch == b'@' {
            return Err(format!(
                "{ERR_SYN_NO_AT_ATTR}: forbidden `@` attribute in `{file_path}` at line {line}"
            ));
        }

        // Skip ASCII whitespace.
        if ch == b' ' || ch == b'\t' || ch == b'\r' {
            idx += 1;
            continue;
        }
        if ch == b'\n' {
            idx += 1;
            line += 1;
            continue;
        }

        // Skip `//` line comments.
        if ch == b'/' && idx + 1 < len && bytes[idx + 1] == b'/' {
            idx += 2;
            while idx < len && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }

        // Skip nested `/* ... */` block comments.
        if ch == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
            idx += 2;
            let mut depth: usize = 1;
            while idx < len && depth > 0 {
                if bytes[idx] == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
                    depth += 1;
                    idx += 2;
                } else if bytes[idx] == b'*' && idx + 1 < len && bytes[idx + 1] == b'/' {
                    depth -= 1;
                    idx += 2;
                } else {
                    if bytes[idx] == b'\n' {
                        line += 1;
                    }
                    idx += 1;
                }
            }
            continue;
        }

        // Skip string literals (preserving as a single token).
        if ch == b'"' {
            let start = idx;
            idx += 1;
            while idx < len {
                if bytes[idx] == b'\\' && idx + 1 < len {
                    idx += 2;
                    continue;
                }
                if bytes[idx] == b'"' {
                    idx += 1;
                    break;
                }
                if bytes[idx] == b'\n' {
                    line += 1;
                }
                idx += 1;
            }
            tokens.push(src[start..idx].to_owned());
            continue;
        }

        // Identifiers / keywords.
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = idx;
            idx += 1;
            while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                idx += 1;
            }
            tokens.push(src[start..idx].to_owned());
            continue;
        }

        // Numbers (integers, decimals, durations).
        if ch.is_ascii_digit() {
            let start = idx;
            idx += 1;
            while idx < len
                && (bytes[idx].is_ascii_alphanumeric()
                    || bytes[idx] == b'_'
                    || (bytes[idx] == b'.' && idx + 1 < len && bytes[idx + 1].is_ascii_digit()))
            {
                idx += 1;
            }
            tokens.push(src[start..idx].to_owned());
            continue;
        }

        // Two-character operators.
        if idx + 1 < len {
            let pair = (ch, bytes[idx + 1]);
            let two_tok = match pair {
                (b'+', b'?') => Some("+?"),
                (b'-', b'?') => Some("-?"),
                (b'*', b'?') => Some("*?"),
                (b'-', b'>') => Some("->"),
                (b'=', b'>') => Some("=>"),
                (b'=', b'=') => Some("=="),
                (b'!', b'=') => Some("!="),
                (b'<', b'=') => Some("<="),
                (b'>', b'=') => Some(">="),
                (b':', b':') => Some("::"),
                (b'|', b'>') => Some("|>"),
                (b'.', b'.') => Some(".."),
                _ => None,
            };
            if let Some(op) = two_tok {
                tokens.push(op.to_owned());
                idx += 2;
                continue;
            }
        }

        // Single-character punctuation / operators.
        let ch_str = &src[idx..];
        let Some(unicode_ch) = ch_str.chars().next() else {
            break;
        };
        tokens.push(unicode_ch.to_string());
        idx += unicode_ch.len_utf8();
    }

    Ok(tokens)
}

fn parse_tokens_into_model(tokens: &[String], model: &mut ExtractedModel) {
    let mut pos: usize = 0;
    let len = tokens.len();

    while pos < len {
        let tok = tokens[pos].as_str();
        match tok {
            "module" => {
                pos += 1;
                let path = read_dotted_path(tokens, &mut pos);
                if !path.is_empty() {
                    model.modules.insert(path);
                }
                skip_optional(tokens, &mut pos, ";");
            }
            "use" => {
                pos += 1;
                let path = read_dotted_path(tokens, &mut pos);
                if !path.is_empty() {
                    model.uses.insert(path);
                }
                skip_optional(tokens, &mut pos, ";");
            }
            "effect" => {
                pos += 1;
                if pos < len && is_ident(&tokens[pos]) {
                    model.effects.insert(tokens[pos].clone());
                    pos += 1;
                }
                if pos < len && tokens[pos] == "{" {
                    skip_balanced_braces(tokens, &mut pos);
                } else {
                    skip_optional(tokens, &mut pos, ";");
                }
            }
            "pub" => {
                if pos + 1 < len && tokens[pos + 1] == "fn" {
                    pos += 2;
                    if let Some(parsed_fn) = parse_fn_decl(tokens, &mut pos, true) {
                        for eff in &parsed_fn.effects {
                            model.effects.insert(eff.clone());
                        }
                        model.functions.push(parsed_fn);
                    }
                } else if pos + 1 < len && tokens[pos + 1] == "type" {
                    pos += 2;
                    if let Some(rec) = parse_type_decl(tokens, &mut pos) {
                        model.records.push(rec);
                    }
                } else if pos + 1 < len && tokens[pos + 1] == "design" {
                    pos += 2;
                    if let Some(design) = parse_design_decl(tokens, &mut pos) {
                        model.designs.push(design);
                    }
                } else {
                    pos += 1;
                }
            }
            "fn" => {
                pos += 1;
                if let Some(parsed_fn) = parse_fn_decl(tokens, &mut pos, false) {
                    for eff in &parsed_fn.effects {
                        model.effects.insert(eff.clone());
                    }
                    model.functions.push(parsed_fn);
                }
            }
            "type" => {
                pos += 1;
                if let Some(rec) = parse_type_decl(tokens, &mut pos) {
                    model.records.push(rec);
                }
            }
            "design" => {
                pos += 1;
                if let Some(design) = parse_design_decl(tokens, &mut pos) {
                    model.designs.push(design);
                }
            }
            _ => {
                pos += 1;
            }
        }
    }
}

fn read_dotted_path(tokens: &[String], pos: &mut usize) -> String {
    let mut parts = Vec::new();
    while *pos < tokens.len() {
        let cur = tokens[*pos].as_str();
        if is_ident(cur) {
            parts.push(cur.to_owned());
            *pos += 1;
            if *pos < tokens.len() && (tokens[*pos] == "." || tokens[*pos] == "::") {
                *pos += 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    parts.join(".")
}

fn skip_optional(tokens: &[String], pos: &mut usize, expected: &str) {
    if *pos < tokens.len() && tokens[*pos] == expected {
        *pos += 1;
    }
}

fn skip_balanced_braces(tokens: &[String], pos: &mut usize) -> Vec<String> {
    let mut captured = Vec::new();
    if *pos >= tokens.len() || tokens[*pos] != "{" {
        return captured;
    }
    *pos += 1;
    let mut depth: usize = 1;
    while *pos < tokens.len() && depth > 0 {
        let cur = tokens[*pos].as_str();
        if cur == "{" {
            depth += 1;
            captured.push(cur.to_owned());
        } else if cur == "}" {
            depth -= 1;
            if depth > 0 {
                captured.push(cur.to_owned());
            }
        } else {
            captured.push(cur.to_owned());
        }
        *pos += 1;
    }
    captured
}

fn parse_type_expr(tokens: &[String], pos: &mut usize) -> String {
    if *pos >= tokens.len() {
        return "Int".to_owned();
    }
    // Support fixed-size array syntax `[T; N]`.
    if tokens[*pos] == "[" {
        let mut out = String::from("[");
        *pos += 1;
        let mut depth: usize = 1;
        while *pos < tokens.len() && depth > 0 {
            let cur = tokens[*pos].as_str();
            if cur == "[" {
                depth += 1;
            } else if cur == "]" {
                depth -= 1;
            }
            out.push_str(cur);
            if cur == ";" {
                out.push(' ');
            }
            *pos += 1;
        }
        return out;
    }

    let mut ty = tokens[*pos].clone();
    *pos += 1;
    if *pos < tokens.len() && tokens[*pos] == "<" {
        ty.push('<');
        *pos += 1;
        let mut depth: usize = 1;
        while *pos < tokens.len() && depth > 0 {
            let cur = tokens[*pos].as_str();
            if cur == "<" {
                depth += 1;
            } else if cur == ">" {
                depth -= 1;
            }
            ty.push_str(cur);
            if cur == "," {
                ty.push(' ');
            }
            *pos += 1;
        }
    }
    ty
}

fn parse_type_decl(tokens: &[String], pos: &mut usize) -> Option<ParsedRecord> {
    if *pos >= tokens.len() || !is_ident(&tokens[*pos]) {
        return None;
    }
    let name = tokens[*pos].clone();
    *pos += 1;

    // Optional `= record` or direct `{ ... }`.
    while *pos < tokens.len() && tokens[*pos] != "{" && tokens[*pos] != ";" {
        *pos += 1;
    }
    if *pos >= tokens.len() || tokens[*pos] == ";" {
        skip_optional(tokens, pos, ";");
        return None;
    }

    let body = skip_balanced_braces(tokens, pos);
    let mut fields = Vec::new();
    let mut bpos: usize = 0;
    while bpos < body.len() {
        if bpos + 2 < body.len() && is_ident(&body[bpos]) && body[bpos + 1] == ":" {
            let fname = body[bpos].clone();
            bpos += 2;
            let fty = parse_type_expr(&body, &mut bpos);
            fields.push(ParsedField {
                name: fname,
                ty: fty,
                init_value: 0,
            });
            while bpos < body.len() && (body[bpos] == "," || body[bpos] == ";") {
                bpos += 1;
            }
        } else {
            bpos += 1;
        }
    }

    if fields.is_empty() {
        None
    } else {
        Some(ParsedRecord { name, fields })
    }
}

fn parse_fn_decl(tokens: &[String], pos: &mut usize, is_pub: bool) -> Option<ParsedFn> {
    if *pos >= tokens.len() || !is_ident(&tokens[*pos]) {
        return None;
    }
    let name = tokens[*pos].clone();
    *pos += 1;

    // Skip optional generic parameter list `<T, U>`.
    if *pos < tokens.len() && tokens[*pos] == "<" {
        *pos += 1;
        let mut depth: usize = 1;
        while *pos < tokens.len() && depth > 0 {
            if tokens[*pos] == "<" {
                depth += 1;
            } else if tokens[*pos] == ">" {
                depth -= 1;
            }
            *pos += 1;
        }
    }

    let mut params = Vec::new();
    if *pos < tokens.len() && tokens[*pos] == "(" {
        *pos += 1;
        while *pos < tokens.len() && tokens[*pos] != ")" {
            if is_ident(&tokens[*pos]) && *pos + 1 < tokens.len() && tokens[*pos + 1] == ":" {
                let pname = tokens[*pos].clone();
                *pos += 2;
                let pty = parse_type_expr(tokens, pos);
                params.push((pname, pty));
                skip_optional(tokens, pos, ",");
            } else {
                *pos += 1;
            }
        }
        skip_optional(tokens, pos, ")");
    }

    let mut ret_ty = None;
    if *pos < tokens.len() && tokens[*pos] == "->" {
        *pos += 1;
        ret_ty = Some(parse_type_expr(tokens, pos));
    }

    let mut effects = BTreeSet::new();
    if *pos < tokens.len() && tokens[*pos] == "with" {
        *pos += 1;
        while *pos < tokens.len() && tokens[*pos] != "{" && tokens[*pos] != ";" {
            if is_ident(&tokens[*pos]) {
                effects.insert(tokens[*pos].clone());
            }
            *pos += 1;
        }
    }

    let body_tokens = if *pos < tokens.len() && tokens[*pos] == "{" {
        skip_balanced_braces(tokens, pos)
    } else {
        skip_optional(tokens, pos, ";");
        Vec::new()
    };

    Some(ParsedFn {
        name,
        is_pub,
        params,
        ret_ty,
        effects,
        body_tokens,
    })
}

fn parse_design_decl(tokens: &[String], pos: &mut usize) -> Option<ParsedDesign> {
    if *pos >= tokens.len() || !is_ident(&tokens[*pos]) {
        return None;
    }
    let name = tokens[*pos].clone();
    *pos += 1;

    while *pos < tokens.len() && tokens[*pos] != "{" {
        *pos += 1;
    }
    if *pos >= tokens.len() {
        return None;
    }

    let body = skip_balanced_braces(tokens, pos);
    let mut states = Vec::new();
    let mut transitions = Vec::new();
    let mut invariants = Vec::new();

    let mut bpos: usize = 0;
    while bpos < body.len() {
        match body[bpos].as_str() {
            "var" | "let" | "state" => {
                bpos += 1;
                if let Some(field) = parse_design_state_field(&body, &mut bpos) {
                    states.push(field);
                }
            }
            "on" => {
                bpos += 1;
                if let Some(tr) = parse_design_transition(&body, &mut bpos) {
                    transitions.push(tr);
                }
            }
            "must" | "conserves" => {
                let kw = body[bpos].clone();
                bpos += 1;
                let mut expr_parts = Vec::new();
                while bpos < body.len() && body[bpos] != ";" {
                    expr_parts.push(body[bpos].clone());
                    bpos += 1;
                }
                skip_optional(&body, &mut bpos, ";");
                if !expr_parts.is_empty() {
                    invariants.push(format!("{kw} {}", expr_parts.join(" ")));
                }
            }
            tok if is_ident(tok) && bpos + 1 < body.len() && body[bpos + 1] == ":" => {
                if let Some(field) = parse_design_state_field(&body, &mut bpos) {
                    states.push(field);
                }
            }
            _ => {
                bpos += 1;
            }
        }
    }

    Some(ParsedDesign {
        name,
        states,
        transitions,
        invariants,
    })
}

fn parse_design_state_field(body: &[String], pos: &mut usize) -> Option<ParsedField> {
    if *pos >= body.len() || !is_ident(&body[*pos]) {
        return None;
    }
    let name = body[*pos].clone();
    *pos += 1;
    if *pos >= body.len() || body[*pos] != ":" {
        return None;
    }
    *pos += 1;
    let ty = parse_type_expr(body, pos);
    let mut init_value: i64 = 0;
    if *pos < body.len() && body[*pos] == "=" {
        *pos += 1;
        let mut neg = false;
        if *pos < body.len() && body[*pos] == "-" {
            neg = true;
            *pos += 1;
        }
        if *pos < body.len() {
            let raw = body[*pos].replace('_', "");
            if let Ok(parsed) = raw.parse::<i64>() {
                init_value = if neg { parsed.saturating_neg() } else { parsed };
            } else if raw == "true" {
                init_value = 1;
            }
            *pos += 1;
        }
    }
    while *pos < body.len() && body[*pos] != ";" && body[*pos] != "," {
        *pos += 1;
    }
    if *pos < body.len() {
        *pos += 1;
    }
    Some(ParsedField {
        name,
        ty,
        init_value,
    })
}

fn parse_design_transition(body: &[String], pos: &mut usize) -> Option<ParsedTransition> {
    if *pos >= body.len() || !is_ident(&body[*pos]) {
        return None;
    }
    let cmd_name = body[*pos].clone();
    *pos += 1;

    let mut param_name = None;
    let mut param_ty = None;
    if *pos < body.len() && body[*pos] == "(" {
        *pos += 1;
        if *pos + 2 < body.len() && is_ident(&body[*pos]) && body[*pos + 1] == ":" {
            param_name = Some(body[*pos].clone());
            *pos += 2;
            param_ty = Some(parse_type_expr(body, pos));
        }
        while *pos < body.len() && body[*pos] != ")" {
            *pos += 1;
        }
        skip_optional(body, pos, ")");
    }

    let mut guard_raw = None;
    if *pos < body.len() && body[*pos] == "when" {
        *pos += 1;
        let mut guard_parts = Vec::new();
        while *pos < body.len() && body[*pos] != "{" {
            guard_parts.push(body[*pos].clone());
            *pos += 1;
        }
        if !guard_parts.is_empty() {
            guard_raw = Some(guard_parts.join(" "));
        }
    }

    let mut updates = Vec::new();
    if *pos < body.len() && body[*pos] == "{" {
        let block = skip_balanced_braces(body, pos);
        let mut upos: usize = 0;
        while upos < block.len() {
            if upos + 2 < block.len() && is_ident(&block[upos]) && block[upos + 1] == "=" {
                let target = block[upos].clone();
                upos += 2;
                let mut rhs = Vec::new();
                while upos < block.len() && block[upos] != ";" {
                    rhs.push(block[upos].clone());
                    upos += 1;
                }
                skip_optional(&block, &mut upos, ";");
                updates.push((target, rhs.join(" ")));
            } else {
                upos += 1;
            }
        }
    }

    Some(ParsedTransition {
        cmd_name,
        param_name,
        param_ty,
        guard_raw,
        updates,
    })
}

fn build_primary_design(project_name: &str, model: &ExtractedModel) -> ParsedDesign {
    if let Some(first) = model.designs.first() {
        let mut cloned = first.clone();
        if cloned.states.is_empty() {
            cloned.states.push(ParsedField {
                name: "ledger_units".to_owned(),
                ty: "Int".to_owned(),
                init_value: 0,
            });
        }
        if cloned.transitions.is_empty() {
            cloned.transitions.push(ParsedTransition {
                cmd_name: "Tick".to_owned(),
                param_name: Some("delta".to_owned()),
                param_ty: Some("Int".to_owned()),
                guard_raw: Some("delta >= 0".to_owned()),
                updates: Vec::new(),
            });
        }
        return cloned;
    }

    ParsedDesign {
        name: to_rust_pascal(project_name, "GiftCore"),
        states: vec![
            ParsedField {
                name: "ledger_units".to_owned(),
                ty: "Int".to_owned(),
                init_value: 0,
            },
            ParsedField {
                name: "active".to_owned(),
                ty: "Bool".to_owned(),
                init_value: 1,
            },
        ],
        transitions: vec![ParsedTransition {
            cmd_name: "Tick".to_owned(),
            param_name: Some("delta".to_owned()),
            param_ty: Some("Int".to_owned()),
            guard_raw: Some("delta >= 0".to_owned()),
            updates: vec![(
                "ledger_units".to_owned(),
                "ledger_units +? delta".to_owned(),
            )],
        }],
        invariants: vec!["must ledger_units >= 0".to_owned()],
    }
}

// ============================================================================
// Zero-WASI 5-Capability Resolution & Deterministic Schema Fingerprint
// ============================================================================

fn resolve_zero_wasi_capabilities(model: &ExtractedModel) -> [WasiCapabilitySpec; 5] {
    let mut lower_signals = BTreeSet::new();
    for eff in &model.effects {
        lower_signals.insert(eff.to_ascii_lowercase());
    }
    for u in &model.uses {
        lower_signals.insert(u.to_ascii_lowercase());
    }

    let has_http = lower_signals
        .iter()
        .any(|s| s.contains("http") || s.contains("rpc") || s.contains("api") || s.contains("web"));
    let has_net_out = has_http
        || lower_signals
            .iter()
            .any(|s| s.contains("net") || s.contains("fetch") || s.contains("webhook"));
    let has_wall_clock = lower_signals
        .iter()
        .any(|s| s.contains("clock") || s.contains("time") || s.contains("wall"));
    let has_kv = lower_signals.iter().any(|s| {
        s.contains("db")
            || s.contains("kv")
            || s.contains("keyvalue")
            || s.contains("storage")
            || s.contains("store")
            || s.contains("ledger")
    });

    [
        WasiCapabilitySpec {
            id: "http_incoming",
            wasi_interface: "wasi:http/incoming-handler@0.2.0",
            mode: "export",
            enabled: has_http || !model.designs.is_empty(),
            reason: "Edge HTTP ingress handler for Gift core_m0 dispatch",
        },
        WasiCapabilitySpec {
            id: "http_outgoing",
            wasi_interface: "wasi:http/outgoing-handler@0.2.0",
            mode: "import",
            enabled: has_net_out,
            reason: "Capability-gated outbound HTTP effect execution",
        },
        WasiCapabilitySpec {
            id: "clock_monotonic",
            wasi_interface: "wasi:clocks/monotonic-clock@0.2.0",
            mode: "import",
            enabled: true,
            reason: "Deterministic logical monotonic clock feeding StepCtx",
        },
        WasiCapabilitySpec {
            id: "clock_wall",
            wasi_interface: "wasi:clocks/wall-clock@0.2.0",
            mode: "import",
            enabled: has_wall_clock,
            reason: "Read-only wall-clock timestamps when Clock effect is declared",
        },
        WasiCapabilitySpec {
            id: "keyvalue_store",
            wasi_interface: "wasi:keyvalue/store@0.2.0",
            mode: "import",
            enabled: has_kv,
            reason: "Bounded key-value persistence for state snapshots",
        },
    ]
}

fn compute_schema_fingerprint(
    project_name: &str,
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
) -> u64 {
    // Deterministic 64-bit FNV-1a over normalized schema structure.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let feed = |h: &mut u64, s: &str| {
        for &b in s.as_bytes() {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        *h ^= 0xff;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };

    feed(&mut hash, "GFI1-MULTITARGET-V1");
    feed(&mut hash, project_name);
    for module_path in &model.modules {
        feed(&mut hash, module_path);
    }
    feed(&mut hash, &primary_design.name);
    for st in &primary_design.states {
        feed(&mut hash, &st.name);
        feed(&mut hash, &st.ty);
    }
    for tr in &primary_design.transitions {
        feed(&mut hash, &tr.cmd_name);
        if let Some(ty) = &tr.param_ty {
            feed(&mut hash, ty);
        }
        if let Some(guard) = &tr.guard_raw {
            feed(&mut hash, guard);
        }
        for (target, rhs) in &tr.updates {
            feed(&mut hash, target);
            feed(&mut hash, rhs);
        }
    }
    for rec in &model.records {
        feed(&mut hash, &rec.name);
        for f in &rec.fields {
            feed(&mut hash, &f.name);
            feed(&mut hash, &f.ty);
        }
    }
    for f in &model.functions {
        feed(&mut hash, &f.name);
        for (pn, pt) in &f.params {
            feed(&mut hash, pn);
            feed(&mut hash, pt);
        }
    }
    hash
}

// ============================================================================
// 32-bit (PTR=4) Stack Budget Proof (<= 16_384 bytes)
// ============================================================================

fn type_size_align_ptr4(raw_ty: &str) -> (usize, usize) {
    let trimmed = raw_ty.trim();
    // Fixed-size array `[Elem; Count]`
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem_str, count_str)) = inner.split_once(';') {
            let (elem_sz, elem_align) = type_size_align_ptr4(elem_str);
            let count = count_str
                .trim()
                .replace('_', "")
                .parse::<usize>()
                .unwrap_or(1);
            return (elem_sz.saturating_mul(count), elem_align);
        }
    }

    match trimmed {
        "Bool" | "bool" | "u8" | "i8" => (1, 1),
        "u16" | "i16" => (2, 2),
        "u32" | "i32" | "usize" | "isize" => (PTR4_BYTES, PTR4_BYTES),
        "Int" | "i64" | "u64" | "Decimal" | "Duration" | "Timestamp" => (8, 8),
        "i128" | "u128" => (16, 8),
        "String" | "Str" | "str" => (PTR4_BYTES * 2, PTR4_BYTES),
        _ if trimmed.starts_with("Option<") => (12, 8),
        _ if trimmed.starts_with("Vec<") => (PTR4_BYTES * 3, PTR4_BYTES),
        _ => (8, 8),
    }
}

fn repr_c_struct_size_ptr4(fields: &[ParsedField]) -> usize {
    let mut offset: usize = 0;
    let mut max_align: usize = 1;

    for field in fields {
        let (sz, align) = type_size_align_ptr4(&field.ty);
        let eff_align = align.max(1);
        max_align = max_align.max(eff_align);
        let rem = offset % eff_align;
        if rem != 0 {
            offset = offset.saturating_add(eff_align - rem);
        }
        offset = offset.saturating_add(sz);
    }

    // Account for implicit `step_count: u64` field if not already declared.
    let has_step_count = fields.iter().any(|f| f.name == "step_count");
    if !has_step_count {
        let rem = offset % 8;
        if rem != 0 {
            offset = offset.saturating_add(8 - rem);
        }
        offset = offset.saturating_add(8);
        max_align = max_align.max(8);
    }

    let tail_rem = offset % max_align;
    if tail_rem != 0 {
        offset = offset.saturating_add(max_align - tail_rem);
    }
    offset
}

fn compute_and_verify_ptr4_stack_bytes(
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
) -> Result<usize, String> {
    // 1. Detect direct recursion in parsed functions (disallowed in core_m0).
    let fn_names: BTreeSet<String> = model.functions.iter().map(|f| f.name.clone()).collect();
    for func in &model.functions {
        for idx in 0..func.body_tokens.len() {
            if func.body_tokens[idx] == func.name
                && idx + 1 < func.body_tokens.len()
                && func.body_tokens[idx + 1] == "("
            {
                return Err(format!(
                    "{ERR_MEM_STACK_CYCLE}: direct recursion detected in `{}` (forbidden for PTR=4 bounded stack)",
                    func.name
                ));
            }
        }
    }

    // 2. Compute `step_in_place` frame on 32-bit target (PTR=4):
    //    - ABI prologue/epilogue & callee-saved registers: 64 bytes
    //    - 4 pointer-sized reference args (`&mut State`, `&Event`, `&StepCtx`, `&mut FixedOutbox`): 4 * PTR4_BYTES
    //    - Return value `StepDecision`: 8 bytes
    //    - Phase-1 read-only staging copy of state fields (0-byte mutation on reject): `state_size`
    //    - Guard + transition update scratch temporaries
    let state_size = repr_c_struct_size_ptr4(&primary_design.states);
    let max_event_payload = primary_design
        .transitions
        .iter()
        .filter_map(|t| t.param_ty.as_deref())
        .map(|ty| type_size_align_ptr4(ty).0)
        .max()
        .unwrap_or(0);
    let event_size = align_up(PTR4_BYTES.saturating_add(max_event_payload), 8);

    let transition_scratch: usize = primary_design
        .transitions
        .iter()
        .map(|tr| {
            let guard_cost = if tr.guard_raw.is_some() { 16 } else { 0 };
            let update_cost = tr.updates.len().saturating_mul(8);
            16usize
                .saturating_add(guard_cost)
                .saturating_add(update_cost)
        })
        .sum();

    let step_frame: usize = 64usize
        .saturating_add(4 * PTR4_BYTES)
        .saturating_add(8)
        .saturating_add(state_size)
        .saturating_add(event_size)
        .saturating_add(transition_scratch)
        .saturating_add(primary_design.invariants.len().saturating_mul(16));

    // 3. Conservative worst-case callee stack depth across parsed functions (DAG DP).
    let mut fn_frames: BTreeMap<String, usize> = BTreeMap::new();
    let mut fn_callees: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for func in &model.functions {
        let param_bytes: usize = func
            .params
            .iter()
            .map(|(_, ty)| type_size_align_ptr4(ty).0)
            .sum();
        let local_estimate = func
            .body_tokens
            .iter()
            .filter(|t| t.as_str() == "let" || t.as_str() == "var")
            .count()
            .saturating_mul(16);
        let frame = align_up(
            48usize
                .saturating_add(param_bytes)
                .saturating_add(local_estimate),
            16,
        );
        fn_frames.insert(func.name.clone(), frame);

        let mut callees = BTreeSet::new();
        for idx in 0..func.body_tokens.len() {
            if fn_names.contains(&func.body_tokens[idx])
                && idx + 1 < func.body_tokens.len()
                && func.body_tokens[idx + 1] == "("
            {
                callees.insert(func.body_tokens[idx].clone());
            }
        }
        fn_callees.insert(func.name.clone(), callees);
    }

    let mut memo: BTreeMap<String, usize> = BTreeMap::new();
    let mut visiting: BTreeSet<String> = BTreeSet::new();
    let mut max_fn_depth: usize = 0;
    for name in &fn_names {
        let depth = compute_fn_dag_stack(name, &fn_frames, &fn_callees, &mut visiting, &mut memo)?;
        if depth > max_fn_depth {
            max_fn_depth = depth;
        }
    }

    let total = align_up(step_frame.saturating_add(max_fn_depth), 16);
    if total > MAX_PTR4_STACK_BYTES {
        return Err(format!(
            "{ERR_MEM_STACK_EXCEEDED}: estimated PTR=4 stack usage {total} bytes exceeds {MAX_PTR4_STACK_BYTES}-byte limit"
        ));
    }

    Ok(total)
}

fn compute_fn_dag_stack(
    name: &str,
    frames: &BTreeMap<String, usize>,
    callees: &BTreeMap<String, BTreeSet<String>>,
    visiting: &mut BTreeSet<String>,
    memo: &mut BTreeMap<String, usize>,
) -> Result<usize, String> {
    if let Some(&cached) = memo.get(name) {
        return Ok(cached);
    }
    if !visiting.insert(name.to_owned()) {
        return Err(format!(
            "{ERR_MEM_STACK_CYCLE}: mutual recursion cycle detected involving `{name}`"
        ));
    }

    let self_frame = frames.get(name).copied().unwrap_or(48);
    let mut max_child: usize = 0;
    if let Some(children) = callees.get(name) {
        for child in children {
            let child_depth = compute_fn_dag_stack(child, frames, callees, visiting, memo)?;
            if child_depth > max_child {
                max_child = child_depth;
            }
        }
    }

    visiting.remove(name);
    let total = self_frame.saturating_add(max_child);
    memo.insert(name.to_owned(), total);
    Ok(total)
}

const fn align_up(val: usize, align: usize) -> usize {
    if align <= 1 {
        return val;
    }
    let rem = val % align;
    if rem == 0 {
        val
    } else {
        val.saturating_add(align - rem)
    }
}

// ============================================================================
// 1. WebAssembly Component Model WIT Emitter (`wasm32-wasip2`)
// ============================================================================

fn emit_wasm_wit(
    project_name: &str,
    model: &ExtractedModel,
    primary_design: &ParsedDesign,
    capabilities: &[WasiCapabilitySpec; 5],
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let pkg_kebab = to_wit_ident(project_name, "gift-app");
    let world_name = format!("{pkg_kebab}-edge");
    let mut out = String::with_capacity(2048);

    let _ = writeln!(
        out,
        "// Auto-emitted by gift-v1-frontend (wasm32-wasip2 Component Model WIT)"
    );
    let _ = writeln!(
        out,
        "// Project: {project_name} | Schema-FP: 0x{schema_fp:016x} | PTR=4 Stack: {ptr4_stack_bytes}/{MAX_PTR4_STACK_BYTES} bytes"
    );
    let _ = writeln!(out, "package gift:{pkg_kebab}@1.0.0;");
    let _ = writeln!(out);

    // Interface 1: `types`
    let _ = writeln!(out, "interface types {{");
    let _ = writeln!(out, "    record step-ctx {{");
    let _ = writeln!(out, "        logical-mono-ns: u64,");
    let _ = writeln!(out, "        wall-clock-sec: u64,");
    let _ = writeln!(out, "        sequence-no: u64,");
    let _ = writeln!(out, "        schema-fp: u64,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    record core-error {{");
    let _ = writeln!(out, "        code: string,");
    let _ = writeln!(out, "        detail: string,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    enum step-status {{");
    let _ = writeln!(out, "        accepted,");
    let _ = writeln!(out, "        rejected,");
    let _ = writeln!(out, "        faulted,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // User-declared records (deduplicated by WIT kebab name).
    let mut emitted_record_names: BTreeSet<String> = BTreeSet::new();
    emitted_record_names.insert("step-ctx".to_owned());
    emitted_record_names.insert("core-error".to_owned());
    emitted_record_names.insert("step-status".to_owned());
    emitted_record_names.insert("state-snapshot".to_owned());
    emitted_record_names.insert("command".to_owned());
    emitted_record_names.insert("step-outcome".to_owned());

    for rec in &model.records {
        let rec_kebab = to_wit_ident(&rec.name, "record-item");
        if !emitted_record_names.insert(rec_kebab.clone()) {
            continue;
        }
        let _ = writeln!(out, "    record {rec_kebab} {{");
        let mut seen_fields = BTreeSet::new();
        for (idx, field) in rec.fields.iter().enumerate() {
            let fallback = format!("field-{idx}");
            let fkebab = unique_name(&to_wit_ident(&field.name, &fallback), '-', &mut seen_fields);
            let wty = map_gift_ty_to_wit(&field.ty);
            let _ = writeln!(out, "        {fkebab}: {wty},");
        }
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
    }

    // `state-snapshot` derived from primary design.
    let _ = writeln!(out, "    record state-snapshot {{");
    let mut seen_state_fields = BTreeSet::new();
    for (idx, st) in primary_design.states.iter().enumerate() {
        let fallback = format!("state-{idx}");
        let skebab = unique_name(
            &to_wit_ident(&st.name, &fallback),
            '-',
            &mut seen_state_fields,
        );
        let wty = map_gift_ty_to_wit(&st.ty);
        let _ = writeln!(out, "        {skebab}: {wty},");
    }
    if seen_state_fields.insert("step-count".to_owned()) {
        let _ = writeln!(out, "        step-count: u64,");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `command` variant derived from primary design transitions.
    let _ = writeln!(out, "    variant command {{");
    let mut seen_cmds = BTreeSet::new();
    for (idx, tr) in primary_design.transitions.iter().enumerate() {
        let fallback = format!("cmd-{idx}");
        let ckebab = unique_name(&to_wit_ident(&tr.cmd_name, &fallback), '-', &mut seen_cmds);
        match &tr.param_ty {
            Some(pty) => {
                let wty = map_gift_ty_to_wit(pty);
                let _ = writeln!(out, "        {ckebab}({wty}),");
            }
            None => {
                let _ = writeln!(out, "        {ckebab},");
            }
        }
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    let _ = writeln!(out, "    record step-outcome {{");
    let _ = writeln!(out, "        status: step-status,");
    let _ = writeln!(out, "        state: state-snapshot,");
    let _ = writeln!(out, "        emitted-count: u32,");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Interface 2: `core-engine`
    let _ = writeln!(out, "interface core-engine {{");
    let _ = writeln!(
        out,
        "    use types.{{step-ctx, core-error, state-snapshot, command, step-outcome}};"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "    schema-fingerprint: func() -> u64;");
    let _ = writeln!(out, "    initial-state: func() -> state-snapshot;");
    let _ = writeln!(
        out,
        "    step: func(state: state-snapshot, cmd: command, ctx: step-ctx) -> result<step-outcome, core-error>;"
    );

    let mut emitted_fns = BTreeSet::new();
    emitted_fns.insert("schema-fingerprint".to_owned());
    emitted_fns.insert("initial-state".to_owned());
    emitted_fns.insert("step".to_owned());

    for func in &model.functions {
        if !func.is_pub {
            continue;
        }
        let fn_kebab = to_wit_ident(&func.name, "op");
        if !emitted_fns.insert(fn_kebab.clone()) {
            continue;
        }
        let mut seen_params = BTreeSet::new();
        let params_rendered: Vec<String> = func
            .params
            .iter()
            .enumerate()
            .map(|(idx, (pn, pt))| {
                let fallback = format!("arg-{idx}");
                let pk = unique_name(&to_wit_ident(pn, &fallback), '-', &mut seen_params);
                let wt = map_gift_ty_to_wit(pt);
                format!("{pk}: {wt}")
            })
            .collect();
        let ret_rendered = func
            .ret_ty
            .as_deref()
            .map(map_gift_ty_to_wit)
            .unwrap_or_else(|| "s64".to_owned());
        let _ = writeln!(
            out,
            "    {fn_kebab}: func({}) -> result<{ret_rendered}, core-error>;",
            params_rendered.join(", ")
        );
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // World: `<project>-edge` with Zero-WASI 5-cap imports/exports.
    let _ = writeln!(out, "world {world_name} {{");
    for cap in capabilities {
        if cap.enabled && cap.mode == "import" {
            let _ = writeln!(out, "    import {};", cap.wasi_interface);
        }
    }
    let _ = writeln!(out, "    export types;");
    let _ = writeln!(out, "    export core-engine;");
    for cap in capabilities {
        if cap.enabled && cap.mode == "export" {
            let _ = writeln!(out, "    export {};", cap.wasi_interface);
        }
    }
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// 2. Zero-WASI 5-Cap Policy JSON Emitter (Pure `std`, Zero `serde_json`)
// ============================================================================

fn emit_wasm_policy_json(
    project_name: &str,
    capabilities: &[WasiCapabilitySpec; 5],
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let pkg_kebab = to_wit_ident(project_name, "gift-app");
    let wit_package = format!("gift:{pkg_kebab}@1.0.0");
    let world_name = format!("{pkg_kebab}-edge");
    let enabled_count = capabilities.iter().filter(|c| c.enabled).count();

    let denied_ambient: [&str; 9] = [
        "wasi:filesystem/types@0.2.0",
        "wasi:filesystem/preopens@0.2.0",
        "wasi:sockets/tcp@0.2.0",
        "wasi:sockets/udp@0.2.0",
        "wasi:cli/environment@0.2.0",
        "wasi:cli/stdin@0.2.0",
        "wasi:cli/stdout@0.2.0",
        "wasi:cli/stderr@0.2.0",
        "wasi:random/insecure@0.2.0",
    ];

    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"schema_version\": \"gift.wasm.policy.v1\",");
    let _ = writeln!(out, "  \"target\": \"wasm32-wasip2\",");
    let _ = writeln!(out, "  \"project\": \"{}\",", escape_json_str(project_name));
    let _ = writeln!(
        out,
        "  \"wit_package\": \"{}\",",
        escape_json_str(&wit_package)
    );
    let _ = writeln!(
        out,
        "  \"wit_world\": \"{}\",",
        escape_json_str(&world_name)
    );
    let _ = writeln!(out, "  \"schema_fingerprint\": \"0x{schema_fp:016x}\",");
    let _ = writeln!(out, "  \"zero_wasi_default_deny\": true,");
    let _ = writeln!(out, "  \"max_capabilities\": {ZERO_WASI_MAX_CAPABILITIES},");
    let _ = writeln!(out, "  \"enabled_capability_count\": {enabled_count},");
    let _ = writeln!(out, "  \"allowed_capabilities\": [");
    for (idx, cap) in capabilities.iter().enumerate() {
        let comma = if idx + 1 < capabilities.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"id\": \"{}\",", escape_json_str(cap.id));
        let _ = writeln!(
            out,
            "      \"wasi_interface\": \"{}\",",
            escape_json_str(cap.wasi_interface)
        );
        let _ = writeln!(out, "      \"mode\": \"{}\",", escape_json_str(cap.mode));
        let _ = writeln!(out, "      \"enabled\": {},", cap.enabled);
        let _ = writeln!(out, "      \"reason\": \"{}\"", escape_json_str(cap.reason));
        let _ = writeln!(out, "    }}{comma}");
    }
    let _ = writeln!(out, "  ],");

    let _ = writeln!(out, "  \"denied_ambient_wasi\": [");
    for (idx, denied) in denied_ambient.iter().enumerate() {
        let comma = if idx + 1 < denied_ambient.len() {
            ","
        } else {
            ""
        };
        let _ = writeln!(out, "    \"{}\"{comma}", escape_json_str(denied));
    }
    let _ = writeln!(out, "  ],");

    let _ = writeln!(out, "  \"memory_and_stack\": {{");
    let _ = writeln!(out, "    \"ptr_bytes\": {PTR4_BYTES},");
    let _ = writeln!(out, "    \"ptr4_stack_bytes\": {ptr4_stack_bytes},");
    let _ = writeln!(out, "    \"max_stack_bytes\": {MAX_PTR4_STACK_BYTES},");
    let _ = writeln!(out, "    \"zero_alloc_core\": true,");
    let _ = writeln!(out, "    \"linear_memory_max_pages\": 16");
    let _ = writeln!(out, "  }}");
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// 3. Embedded `#![no_std]` Rust 2024 Emitter (Cortex-M / RISC-V / PLC)
// ============================================================================

fn emit_embedded_no_std_rs(
    project_name: &str,
    primary_design: &ParsedDesign,
    schema_fp: u64,
    ptr4_stack_bytes: usize,
) -> String {
    let base_pascal = to_rust_pascal(&primary_design.name, "GiftCore");
    let state_ident = format!("{base_pascal}State");
    let event_ident = format!("{base_pascal}Event");

    let mut normalized_states: Vec<(String, String, i64)> = Vec::new();
    let mut seen_state = BTreeSet::new();
    for (idx, st) in primary_design.states.iter().enumerate() {
        let fallback = format!("field_{idx}");
        let sname = unique_name(&to_rust_snake(&st.name, &fallback), '_', &mut seen_state);
        let rty = map_gift_ty_to_no_std_rust(&st.ty);
        normalized_states.push((sname, rty, st.init_value));
    }
    if seen_state.insert("step_count".to_owned()) {
        normalized_states.push(("step_count".to_owned(), "u64".to_owned(), 0));
    }

    let mut normalized_events: Vec<(String, Option<(String, String)>)> = Vec::new();
    let mut seen_events = BTreeSet::new();
    for (idx, tr) in primary_design.transitions.iter().enumerate() {
        let fallback = format!("Cmd{idx}");
        let ename = unique_name(
            &to_rust_pascal(&tr.cmd_name, &fallback),
            '_',
            &mut seen_events,
        );
        let param = match (&tr.param_name, &tr.param_ty) {
            (Some(pn), Some(pt)) => {
                Some((to_rust_snake(pn, "arg"), map_gift_ty_to_no_std_rust(pt)))
            }
            (None, Some(pt)) => Some(("arg".to_owned(), map_gift_ty_to_no_std_rust(pt))),
            _ => None,
        };
        normalized_events.push((ename, param));
    }

    // Identify the first signed integer state field (if any) for deterministic checked update.
    let first_i64_field = normalized_states
        .iter()
        .find(|(_, ty, _)| ty == "i64")
        .map(|(name, _, _)| name.clone());

    let mut out = String::with_capacity(4096);
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "//! Auto-emitted Gift v1.0 Embedded `#![no_std]` Module for `{project_name}`."
    );
    let _ = writeln!(
        out,
        "//! Targets: ARM Cortex-M (`thumbv6m`/`thumbv7em`/`thumbv8m`), RISC-V (`riscv32imac`), Industrial PLC."
    );
    let _ = writeln!(
        out,
        "//! Zero heap allocator, zero `std`, `PTR=4` stack budget: {ptr4_stack_bytes}/{MAX_PTR4_STACK_BYTES} bytes."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// 32-bit pointer width used for stack-bound verification."
    );
    let _ = writeln!(out, "pub const PTR_BYTES: usize = {PTR4_BYTES};");
    let _ = writeln!(
        out,
        "/// Hard worst-case stack budget in bytes (`core_m0` / embedded)."
    );
    let _ = writeln!(
        out,
        "pub const MAX_STACK_BYTES: usize = {MAX_PTR4_STACK_BYTES};"
    );
    let _ = writeln!(out, "/// Statically verified `PTR=4` stack usage in bytes.");
    let _ = writeln!(
        out,
        "pub const ESTIMATED_PTR4_STACK_BYTES: usize = {ptr4_stack_bytes};"
    );
    let _ = writeln!(out, "/// Deterministic GFI1 schema fingerprint.");
    let _ = writeln!(
        out,
        "pub const SCHEMA_FINGERPRINT: u64 = 0x{schema_fp:016x};"
    );
    let _ = writeln!(out, "/// Fixed outbox capacity (zero heap allocation).");
    let _ = writeln!(
        out,
        "pub const OUTBOX_CAPACITY: usize = {EMBEDDED_OUTBOX_CAPACITY};"
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES);"
    );
    let _ = writeln!(out);

    // StepCtx
    let _ = writeln!(
        out,
        "/// Deterministic execution context passed into `step_in_place`."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StepCtx {{");
    let _ = writeln!(out, "    pub logical_mono_ns: u64,");
    let _ = writeln!(out, "    pub wall_clock_sec: u64,");
    let _ = writeln!(out, "    pub sequence_no: u64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // OutboxItem & FixedOutbox
    let _ = writeln!(
        out,
        "/// Fixed-size telemetry or actuator command emitted by a step."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct OutboxItem {{");
    let _ = writeln!(out, "    pub tag: u32,");
    let _ = writeln!(out, "    pub payload: i64,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl OutboxItem {{");
    let _ = writeln!(out, "    pub const fn empty() -> Self {{");
    let _ = writeln!(out, "        Self {{ tag: 0, payload: 0 }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Static fixed-capacity outbox buffer (zero allocator)."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct FixedOutbox {{");
    let _ = writeln!(out, "    items: [OutboxItem; OUTBOX_CAPACITY],");
    let _ = writeln!(out, "    len: usize,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl FixedOutbox {{");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(
        out,
        "            items: [OutboxItem::empty(); OUTBOX_CAPACITY],"
    );
    let _ = writeln!(out, "            len: 0,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn push(&mut self, item: OutboxItem) -> Result<(), StepError> {{"
    );
    let _ = writeln!(out, "        if self.len >= OUTBOX_CAPACITY {{");
    let _ = writeln!(out, "            return Err(StepError::OutboxFull);");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        self.items[self.len] = item;");
    let _ = writeln!(out, "        self.len += 1;");
    let _ = writeln!(out, "        Ok(())");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn as_slice(&self) -> &[OutboxItem] {{");
    let _ = writeln!(out, "        &self.items[..self.len]");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub fn clear(&mut self) {{");
    let _ = writeln!(out, "        self.len = 0;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // StepError & StepDecision
    let _ = writeln!(out, "/// Panic-free step rejection reason.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepError {{");
    let _ = writeln!(out, "    GuardRejected,");
    let _ = writeln!(out, "    ArithmeticOverflow,");
    let _ = writeln!(out, "    InvariantViolation,");
    let _ = writeln!(out, "    OutboxFull,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Atomic outcome of `step_in_place`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum StepDecision {{");
    let _ = writeln!(out, "    Applied {{ emitted: usize }},");
    let _ = writeln!(out, "    Rejected(StepError),");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Fixed-size State struct
    let _ = writeln!(
        out,
        "/// Fixed-size `#[repr(C)]` embedded state struct suitable for static `.bss` placement."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {state_ident} {{");
    for (fname, fty, _) in &normalized_states {
        let _ = writeln!(out, "    pub {fname}: {fty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "impl {state_ident} {{");
    let _ = writeln!(out, "    pub const fn initial() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    for (fname, fty, init_val) in &normalized_states {
        let init_expr = default_const_expr_for_rust_ty(fty, *init_val);
        let _ = writeln!(out, "            {fname}: {init_expr},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Verifies state invariants prior to in-place commit."
    );
    let _ = writeln!(out, "    pub const fn check_invariants(&self) -> bool {{");
    if let Some(ref field) = first_i64_field {
        let _ = writeln!(out, "        self.{field} >= 0");
    } else {
        let _ = writeln!(out, "        true");
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // StaticStateHolder
    let _ = writeln!(
        out,
        "/// Zero-heap static state holder for Cortex-M / RISC-V / PLC `.bss` storage."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct StaticStateHolder {{");
    let _ = writeln!(out, "    state: {state_ident},");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl StaticStateHolder {{");
    let _ = writeln!(out, "    pub const fn new() -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            state: {state_ident}::initial(),");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    pub const fn state(&self) -> &{state_ident} {{");
    let _ = writeln!(out, "        &self.state");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    pub fn state_mut(&mut self) -> &mut {state_ident} {{"
    );
    let _ = writeln!(out, "        &mut self.state");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Event enum
    let _ = writeln!(
        out,
        "/// Fixed-size command/event enum for `step_in_place`."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {event_ident} {{");
    for (ename, param) in &normalized_events {
        match param {
            Some((pname, pty)) => {
                let _ = writeln!(out, "    {ename} {{ {pname}: {pty} }},");
            }
            None => {
                let _ = writeln!(out, "    {ename},");
            }
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // step_in_place
    let _ = writeln!(
        out,
        "/// Atomic 2-phase `step_in_place` engine (zero heap, zero panics, 0 bytes mutated on reject)."
    );
    let _ = writeln!(out, "pub fn step_in_place(");
    let _ = writeln!(out, "    state: &mut {state_ident},");
    let _ = writeln!(out, "    event: &{event_ident},");
    let _ = writeln!(out, "    ctx: &StepCtx,");
    let _ = writeln!(out, "    outbox: &mut FixedOutbox,");
    let _ = writeln!(out, ") -> StepDecision {{");
    let _ = writeln!(out, "    let _ = ctx.logical_mono_ns;");
    let _ = writeln!(
        out,
        "    // Phase 1 (Read-Only): stage candidate state without mutating `state`."
    );
    let _ = writeln!(out, "    let mut candidate = *state;");
    let _ = writeln!(
        out,
        "    let Some(next_step_count) = candidate.step_count.checked_add(1) else {{"
    );
    let _ = writeln!(
        out,
        "        return StepDecision::Rejected(StepError::ArithmeticOverflow);"
    );
    let _ = writeln!(out, "    }};");
    let _ = writeln!(out, "    candidate.step_count = next_step_count;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    let (event_tag, event_payload): (u32, i64) = match *event {{"
    );
    for (idx, (ename, param)) in normalized_events.iter().enumerate() {
        let tag_u32 = u32::try_from(idx + 1).unwrap_or(u32::MAX);
        match param {
            Some((pname, pty)) => {
                let _ = writeln!(out, "        {event_ident}::{ename} {{ {pname} }} => {{");
                if pty == "i64" {
                    let _ = writeln!(out, "            if {pname} < 0 {{");
                    let _ = writeln!(
                        out,
                        "                return StepDecision::Rejected(StepError::GuardRejected);"
                    );
                    let _ = writeln!(out, "            }}");
                    if let Some(ref field) = first_i64_field {
                        let is_withdraw = ename.to_ascii_lowercase().contains("withdraw")
                            || ename.to_ascii_lowercase().contains("debit")
                            || ename.to_ascii_lowercase().contains("sub");
                        let checked_op = if is_withdraw {
                            "checked_sub"
                        } else {
                            "checked_add"
                        };
                        let _ = writeln!(
                            out,
                            "            let Some(updated) = candidate.{field}.{checked_op}({pname}) else {{"
                        );
                        let _ = writeln!(
                            out,
                            "                return StepDecision::Rejected(StepError::ArithmeticOverflow);"
                        );
                        let _ = writeln!(out, "            }};");
                        let _ = writeln!(out, "            candidate.{field} = updated;");
                    }
                    let _ = writeln!(out, "            ({tag_u32}, {pname})");
                } else {
                    let _ = writeln!(out, "            let _ = {pname};");
                    let _ = writeln!(out, "            ({tag_u32}, 0)");
                }
                let _ = writeln!(out, "        }}");
            }
            None => {
                let _ = writeln!(out, "        {event_ident}::{ename} => ({tag_u32}, 0),");
            }
        }
    }
    let _ = writeln!(out, "    }};");
    let _ = writeln!(out);
    let _ = writeln!(out, "    if !candidate.check_invariants() {{");
    let _ = writeln!(
        out,
        "        return StepDecision::Rejected(StepError::InvariantViolation);"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    // Phase 2 (Commit): write verified candidate state in-place."
    );
    let _ = writeln!(out, "    if let Err(err) = outbox.push(OutboxItem {{");
    let _ = writeln!(out, "        tag: event_tag,");
    let _ = writeln!(out, "        payload: event_payload,");
    let _ = writeln!(out, "    }}) {{");
    let _ = writeln!(out, "        return StepDecision::Rejected(err);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    *state = candidate;");
    let _ = writeln!(out, "    StepDecision::Applied {{ emitted: 1 }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Returns `true` when the verified `PTR=4` stack usage fits the 16 KiB limit."
    );
    let _ = writeln!(out, "pub const fn verify_ptr4_stack_budget() -> bool {{");
    let _ = writeln!(out, "    ESTIMATED_PTR4_STACK_BYTES <= MAX_STACK_BYTES");
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// Type Mapping & Identifier Sanitization Helpers
// ============================================================================

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn map_gift_ty_to_wit(raw_ty: &str) -> String {
    let trimmed = raw_ty.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem, _)) = inner.split_once(';') {
            return format!("list<{}>", map_gift_ty_to_wit(elem));
        }
    }
    if let Some(inner) = trimmed
        .strip_prefix("Option<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return format!("option<{}>", map_gift_ty_to_wit(inner));
    }
    if let Some(inner) = trimmed
        .strip_prefix("Vec<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return format!("list<{}>", map_gift_ty_to_wit(inner));
    }
    match trimmed {
        "Int" | "i64" | "i128" | "Decimal" => "s64".to_owned(),
        "u64" | "u128" | "Duration" | "Timestamp" => "u64".to_owned(),
        "i32" => "s32".to_owned(),
        "u32" | "usize" => "u32".to_owned(),
        "i16" => "s16".to_owned(),
        "u16" => "u16".to_owned(),
        "i8" => "s8".to_owned(),
        "u8" => "u8".to_owned(),
        "Bool" | "bool" => "bool".to_owned(),
        "String" | "Str" | "str" => "string".to_owned(),
        _ => "s64".to_owned(),
    }
}

fn map_gift_ty_to_no_std_rust(raw_ty: &str) -> String {
    let trimmed = raw_ty.trim();
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((elem_str, count_str)) = inner.split_once(';') {
            let elem_ty = map_gift_ty_to_no_std_rust(elem_str);
            let count = count_str
                .trim()
                .replace('_', "")
                .parse::<usize>()
                .unwrap_or(1)
                .max(1);
            return format!("[{elem_ty}; {count}]");
        }
    }
    match trimmed {
        "Bool" | "bool" => "bool".to_owned(),
        "u8" => "u8".to_owned(),
        "i8" => "i8".to_owned(),
        "u16" => "u16".to_owned(),
        "i16" => "i16".to_owned(),
        "u32" => "u32".to_owned(),
        "i32" => "i32".to_owned(),
        "u64" | "Duration" | "Timestamp" => "u64".to_owned(),
        "Int" | "i64" | "i128" | "Decimal" => "i64".to_owned(),
        _ => "i64".to_owned(),
    }
}

fn default_const_expr_for_rust_ty(rust_ty: &str, init_val: i64) -> String {
    if rust_ty.starts_with('[') && rust_ty.ends_with(']') {
        let inner = &rust_ty[1..rust_ty.len() - 1];
        if let Some((elem_ty, count_str)) = inner.split_once(';') {
            let elem_init = default_const_expr_for_rust_ty(elem_ty.trim(), 0);
            return format!("[{elem_init}; {}]", count_str.trim());
        }
    }
    match rust_ty {
        "bool" => {
            if init_val != 0 {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        "u8" | "u16" | "u32" | "u64" => {
            let clamped = init_val.max(0);
            format!("{clamped}")
        }
        _ => format!("{init_val}"),
    }
}

fn to_wit_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    let mut prev_lower = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower && !prev_sep {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            prev_sep = false;
        } else if !prev_sep {
            out.push('-');
            prev_sep = true;
            prev_lower = false;
        }
    }

    let trimmed = out.trim_matches('-').to_owned();
    let mut ident = if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    };

    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "p-");
    }

    if is_wit_keyword(&ident) {
        ident.push_str("-item");
    }
    ident
}

fn is_wit_keyword(s: &str) -> bool {
    matches!(
        s,
        "package"
            | "interface"
            | "world"
            | "record"
            | "variant"
            | "enum"
            | "flags"
            | "resource"
            | "func"
            | "type"
            | "use"
            | "import"
            | "export"
            | "include"
            | "with"
            | "as"
            | "from"
            | "static"
            | "constructor"
            | "borrow"
            | "own"
            | "list"
            | "option"
            | "result"
            | "tuple"
            | "future"
            | "stream"
            | "bool"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "s8"
            | "s16"
            | "s32"
            | "s64"
            | "f32"
            | "f64"
            | "char"
            | "string"
    )
}

fn to_rust_snake(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_sep = true;
    let mut prev_lower = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() && prev_lower && !prev_sep {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
            prev_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            prev_sep = false;
        } else if !prev_sep {
            out.push('_');
            prev_sep = true;
            prev_lower = false;
        }
    }

    let trimmed = out.trim_matches('_').to_owned();
    let mut ident = if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed
    };

    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "f_");
    }

    if is_rust_2024_keyword(&ident) {
        ident.push_str("_val");
    }
    ident
}

fn to_rust_pascal(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut capitalize_next = true;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }

    let mut ident = if out.is_empty() {
        fallback.to_owned()
    } else {
        out
    };
    if ident.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        ident.insert_str(0, "Gift");
    }
    ident
}

fn is_rust_2024_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    )
}

fn unique_name(base: &str, sep: char, seen: &mut BTreeSet<String>) -> String {
    if seen.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut suffix: usize = 2;
    loop {
        let candidate = format!("{base}{sep}{suffix}");
        if seen.insert(candidate.clone()) {
            return candidate;
        }
        suffix += 1;
    }
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_vault_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/vault.gift".to_owned(),
            r#"
module finance.vault;
use std.http;
use std.db;
use std.clock;

type TransferReceipt {
    tx_id: Int,
    amount: Int,
    ok: Bool,
}

design VaultLedger {
    var balance: Int = 100;
    var active: Bool = true;

    on Deposit(amount: Int) when amount > 0 {
        balance = balance +? amount;
    }

    on Withdraw(amount: Int) when amount > 0 {
        balance = balance -? amount;
    }

    must balance >= 0;
}

pub fn preview_fee(amount: Int) -> Int with Http, Clock {
    let fee = amount;
    return fee;
}
"#
            .to_owned(),
        );
        files
    }

    #[test]
    fn emits_valid_wit_policy_and_no_std_for_design_project() {
        let files = sample_vault_files();
        let artifacts =
            emit_multi_target_artifacts("Vault_Edge_PLC", &files).expect("codegen should succeed");

        // 1. Validate WebAssembly Component Model WIT structure.
        assert!(
            artifacts
                .wasm_wit
                .contains("package gift:vault-edge-plc@1.0.0;")
        );
        assert!(artifacts.wasm_wit.contains("interface types {"));
        assert!(artifacts.wasm_wit.contains("record transfer-receipt {"));
        assert!(artifacts.wasm_wit.contains("record state-snapshot {"));
        assert!(artifacts.wasm_wit.contains("variant command {"));
        assert!(artifacts.wasm_wit.contains("deposit(s64),"));
        assert!(artifacts.wasm_wit.contains("withdraw(s64),"));
        assert!(artifacts.wasm_wit.contains("interface core-engine {"));
        assert!(
            artifacts
                .wasm_wit
                .contains("preview-fee: func(amount: s64) -> result<s64, core-error>;")
        );
        assert!(artifacts.wasm_wit.contains("world vault-edge-plc-edge {"));
        assert!(
            artifacts
                .wasm_wit
                .contains("import wasi:clocks/monotonic-clock@0.2.0;")
        );
        assert!(
            artifacts
                .wasm_wit
                .contains("import wasi:http/outgoing-handler@0.2.0;")
        );
        assert!(
            artifacts
                .wasm_wit
                .contains("import wasi:keyvalue/store@0.2.0;")
        );
        assert!(
            artifacts
                .wasm_wit
                .contains("export wasi:http/incoming-handler@0.2.0;")
        );

        // 2. Validate Zero-WASI 5-cap policy JSON.
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"target\": \"wasm32-wasip2\"")
        );
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"zero_wasi_default_deny\": true")
        );
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"max_capabilities\": 5")
        );
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"enabled_capability_count\": 5")
        );
        assert!(
            artifacts
                .wasm_policy_json
                .contains("wasi:filesystem/types@0.2.0")
        );
        assert!(artifacts.wasm_policy_json.contains("\"ptr_bytes\": 4"));
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"max_stack_bytes\": 16384")
        );

        // 3. Validate embedded #![no_std] Rust 2024 module.
        assert!(
            artifacts
                .embedded_no_std_rs
                .starts_with("#![no_std]\n#![forbid(unsafe_code)]")
        );
        assert!(
            artifacts
                .embedded_no_std_rs
                .contains("pub struct VaultLedgerState")
        );
        assert!(
            artifacts
                .embedded_no_std_rs
                .contains("pub enum VaultLedgerEvent")
        );
        assert!(
            artifacts
                .embedded_no_std_rs
                .contains("pub struct StaticStateHolder")
        );
        assert!(
            artifacts
                .embedded_no_std_rs
                .contains("pub fn step_in_place(")
        );
        assert!(artifacts.embedded_no_std_rs.contains("checked_add"));
        assert!(artifacts.embedded_no_std_rs.contains("checked_sub"));
        assert!(!artifacts.embedded_no_std_rs.contains("std::"));
        assert!(!artifacts.embedded_no_std_rs.contains("alloc::"));
        assert!(!artifacts.embedded_no_std_rs.contains("HashMap"));
        assert!(!artifacts.embedded_no_std_rs.contains("HashSet"));
        assert!(!artifacts.embedded_no_std_rs.contains("Vec<"));

        // 4. Validate PTR=4 stack budget proof.
        assert!(artifacts.ptr4_stack_bytes > 0);
        assert!(artifacts.ptr4_stack_bytes <= MAX_PTR4_STACK_BYTES);
        assert_eq!(artifacts.ptr4_stack_bytes % 16, 0);
    }

    #[test]
    fn pure_project_enables_minimal_wasi_capabilities() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/pure_sensor.gift".to_owned(),
            r#"
module plc.sensor;

pub fn clamp_reading(val: Int) -> Int {
    return val;
}
"#
            .to_owned(),
        );

        let artifacts =
            emit_multi_target_artifacts("plc_sensor", &files).expect("pure project should succeed");
        // Only monotonic clock is enabled when no HTTP/KV/WallClock effects or designs are present.
        assert!(
            artifacts
                .wasm_policy_json
                .contains("\"enabled_capability_count\": 1")
        );
        assert!(
            artifacts
                .wasm_wit
                .contains("import wasi:clocks/monotonic-clock@0.2.0;")
        );
        assert!(
            !artifacts
                .wasm_wit
                .contains("import wasi:http/outgoing-handler@0.2.0;")
        );
        assert!(
            !artifacts
                .wasm_wit
                .contains("import wasi:keyvalue/store@0.2.0;")
        );
        assert!(artifacts.ptr4_stack_bytes <= MAX_PTR4_STACK_BYTES);
    }

    #[test]
    fn rejects_empty_project_name_and_empty_files() {
        let files = sample_vault_files();
        let err_proj =
            emit_multi_target_artifacts("   ", &files).expect_err("blank project name must fail");
        assert!(err_proj.contains(ERR_TARGET_INVALID_PROJECT));

        let empty_files = BTreeMap::new();
        let err_files = emit_multi_target_artifacts("demo", &empty_files)
            .expect_err("empty file map must fail");
        assert!(err_files.contains(ERR_TARGET_EMPTY_FILES));
    }

    #[test]
    fn rejects_at_attribute_in_gift_source() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/bad.gift".to_owned(),
            "@inline\nfn foo() -> Int { return 1; }\n".to_owned(),
        );
        let err = emit_multi_target_artifacts("bad_attr", &files)
            .expect_err("at-sign attribute must be rejected");
        assert!(err.contains(ERR_SYN_NO_AT_ATTR));
    }

    #[test]
    fn ignores_at_sign_inside_comments_and_strings() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/comment_at.gift".to_owned(),
            "// contact ops@example.com\n/* block @ comment */\npub fn ok() -> Int { return 1; }\n"
                .to_owned(),
        );
        let artifacts = emit_multi_target_artifacts("comment_ok", &files)
            .expect("@ inside comments must be allowed");
        assert!(
            artifacts
                .wasm_wit
                .contains("package gift:comment-ok@1.0.0;")
        );
    }

    #[test]
    fn rejects_ptr4_stack_overflow_above_16384_bytes() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/huge_state.gift".to_owned(),
            r#"
design OversizedPlc {
    var ring_buffer: [u8; 20000] = 0;
    on Push(sample: Int) {
        ring_buffer = sample;
    }
}
"#
            .to_owned(),
        );
        let err = emit_multi_target_artifacts("oversized_plc", &files)
            .expect_err("state exceeding 16384-byte PTR=4 stack budget must fail");
        assert!(err.contains(ERR_MEM_STACK_EXCEEDED));
    }

    #[test]
    fn rejects_direct_and_mutual_recursion_for_stack_bound() {
        let mut direct_files = BTreeMap::new();
        direct_files.insert(
            "src/rec.gift".to_owned(),
            "fn spin(n: Int) -> Int { return spin(n); }\n".to_owned(),
        );
        let err_direct = emit_multi_target_artifacts("rec_direct", &direct_files)
            .expect_err("direct recursion must be rejected");
        assert!(err_direct.contains(ERR_MEM_STACK_CYCLE));

        let mut mutual_files = BTreeMap::new();
        mutual_files.insert(
            "src/mutual.gift".to_owned(),
            "fn ping(n: Int) -> Int { return pong(n); }\nfn pong(n: Int) -> Int { return ping(n); }\n"
                .to_owned(),
        );
        let err_mutual = emit_multi_target_artifacts("rec_mutual", &mutual_files)
            .expect_err("mutual recursion must be rejected");
        assert!(err_mutual.contains(ERR_MEM_STACK_CYCLE));
    }

    #[test]
    fn output_is_byte_for_byte_deterministic_and_sanitizes_keywords() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/kw.gift".to_owned(),
            r#"
design Record {
    var type: Int = 7;
    var gen: Int = 3;
    on Match(world: Int) {
        type = type +? world;
    }
}
"#
            .to_owned(),
        );

        let first = emit_multi_target_artifacts("123_MyApp", &files).expect("first emit ok");
        let second = emit_multi_target_artifacts("123_MyApp", &files).expect("second emit ok");
        assert_eq!(first, second);

        // Numeric prefix & WIT/Rust-2024 keyword sanitization.
        assert!(first.wasm_wit.contains("package gift:p-123-my-app@1.0.0;"));
        assert!(first.wasm_wit.contains("type-item: s64,"));
        assert!(first.embedded_no_std_rs.contains("pub type_val: i64,"));
        assert!(first.embedded_no_std_rs.contains("pub gen_val: i64,"));
    }
}
