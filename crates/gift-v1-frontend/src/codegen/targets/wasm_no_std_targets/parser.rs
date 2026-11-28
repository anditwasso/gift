//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::helpers::{is_ident, to_rust_pascal};
use super::{
    ERR_SYN_NO_AT_ATTR, ExtractedModel, ParsedDesign, ParsedField, ParsedFn, ParsedRecord,
    ParsedTransition,
};

// ============================================================================
// Lightweight Standalone Gift v1 Tokenizer & Structural Extractor
// ============================================================================

pub(super) fn tokenize_source(file_path: &str, src: &str) -> Result<Vec<String>, String> {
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

pub(super) fn parse_tokens_into_model(tokens: &[String], model: &mut ExtractedModel) {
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

pub(super) fn build_primary_design(project_name: &str, model: &ExtractedModel) -> ParsedDesign {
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
