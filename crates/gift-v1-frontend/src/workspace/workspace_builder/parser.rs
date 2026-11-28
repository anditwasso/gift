//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Lightweight deterministic Gift v1.0 source parser for workspace builds.

use crate::module_resolver::validate_no_wildcard_import;

use super::util::{
    byte_offset_to_line_col, find_line_end, find_matching_brace, find_matching_delim,
    find_top_level_char, skip_ws_and_comments, strip_keyword,
};
use super::{
    GiftDesign, GiftFunction, GiftParam, GiftStateField, GiftTransition, LocalSpan,
    ParsedGiftModule,
};

pub(super) fn parse_gift_source(source: &str, rel_path: &str) -> Result<ParsedGiftModule, String> {
    let mut parsed = ParsedGiftModule::default();

    // Always record a top-level file span.
    parsed.spans.push(LocalSpan {
        start_byte: 0,
        end_byte: u32::try_from(source.len()).unwrap_or(u32::MAX),
        line: 1,
        col: 1,
    });

    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;

    while pos < len {
        skip_ws_and_comments(source, &mut pos);
        if pos >= len {
            break;
        }

        let item_start = pos;
        let (line, col) = byte_offset_to_line_col(source, item_start);
        let rest = &source[pos..];

        if let Some(after_mod) = strip_keyword(rest, "module") {
            let line_end = find_line_end(source, pos);
            let decl = after_mod
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !decl.is_empty() {
                parsed.declared_module = Some(decl.to_string());
            }
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(line_end).unwrap_or(u32::MAX),
                line,
                col,
            });
            pos = line_end;
            continue;
        }

        if let Some(after_use) = strip_keyword(rest, "use") {
            let line_end = find_line_end(source, pos);
            let imp = after_use
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !imp.is_empty() {
                validate_no_wildcard_import(rel_path, imp)?;
                parsed.imports.push(imp.to_string());
            }
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(line_end).unwrap_or(u32::MAX),
                line,
                col,
            });
            pos = line_end;
            continue;
        }

        // Handle optional `pub` modifier before `fn` or `design`.
        let mut decl_offset = pos;
        if let Some(after_pub) = strip_keyword(rest, "pub") {
            let consumed = rest.len() - after_pub.len();
            decl_offset += consumed;
            skip_ws_and_comments(source, &mut decl_offset);
        }

        let decl_rest = &source[decl_offset..];
        if strip_keyword(decl_rest, "design").is_some() {
            let Some((design, next_pos)) = parse_design_block(source, decl_offset) else {
                return Err(format!(
                    "E-SYN-INVALID-DESIGN: failed to parse `design` declaration at {rel_path}:{line}:{col}"
                ));
            };
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(next_pos).unwrap_or(u32::MAX),
                line,
                col,
            });
            parsed.designs.push(design);
            pos = next_pos;
            continue;
        }

        if strip_keyword(decl_rest, "fn").is_some() {
            let Some((func, next_pos)) = parse_fn_block(source, decl_offset) else {
                return Err(format!(
                    "E-SYN-INVALID-FN: failed to parse `fn` declaration at {rel_path}:{line}:{col}"
                ));
            };
            parsed.spans.push(LocalSpan {
                start_byte: u32::try_from(item_start).unwrap_or(u32::MAX),
                end_byte: u32::try_from(next_pos).unwrap_or(u32::MAX),
                line,
                col,
            });
            parsed.functions.push(func);
            pos = next_pos;
            continue;
        }

        let line_end = find_line_end(source, pos);
        let snippet = source[pos..line_end].trim();
        return Err(format!(
            "E-SYN-TOP-LEVEL: unrecognized top-level statement at {rel_path}:{line}:{col}: `{snippet}`"
        ));
    }

    Ok(parsed)
}

fn parse_fn_block(source: &str, start: usize) -> Option<(GiftFunction, usize)> {
    let rest = &source[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(source, open_brace)?;
    let body = source[open_brace + 1..close_brace].trim().to_string();

    let after_fn = strip_keyword(header, "fn")?.trim();
    let paren_open = after_fn.find('(')?;
    let raw_name = after_fn[..paren_open]
        .split('<')
        .next()
        .unwrap_or("")
        .trim();
    if raw_name.is_empty() {
        return None;
    }

    let paren_close = find_matching_delim(&after_fn[paren_open..], '(', ')')? + paren_open;
    let params_str = &after_fn[paren_open + 1..paren_close];
    let params = parse_param_list(params_str);

    let tail = after_fn[paren_close + 1..].trim();
    let mut ret_type = "()".to_string();
    let mut effects = Vec::new();
    let mut contracts = Vec::new();

    if let Some(arrow_idx) = tail.find("->") {
        let after_arrow = tail[arrow_idx + 2..].trim();
        let ret_token = after_arrow
            .split_whitespace()
            .next()
            .unwrap_or("()")
            .trim_end_matches('{');
        if !ret_token.is_empty() {
            ret_type = ret_token.to_string();
        }
    }

    if let Some(eff_idx) = tail.find("effects(") {
        let eff_slice = &tail[eff_idx + "effects(".len()..];
        if let Some(end_idx) = eff_slice.find(')') {
            for item in eff_slice[..end_idx].split(',') {
                let clean = item.trim();
                if !clean.is_empty() {
                    effects.push(clean.to_string());
                }
            }
        }
    }

    for kw in ["requires", "ensures"] {
        if let Some(idx) = tail.find(kw) {
            contracts.push(tail[idx..].trim().to_string());
        }
    }

    Some((
        GiftFunction {
            name: raw_name.to_string(),
            params,
            ret_type,
            effects,
            contracts,
            body,
        },
        close_brace + 1,
    ))
}

fn parse_design_block(source: &str, start: usize) -> Option<(GiftDesign, usize)> {
    let rest = &source[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let after_design = strip_keyword(header, "design")?.trim();
    let design_name = after_design
        .split(|c: char| c.is_whitespace() || c == '<' || c == ':')
        .next()
        .unwrap_or("")
        .trim();
    if design_name.is_empty() {
        return None;
    }

    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(source, open_brace)?;
    let inner = &source[open_brace + 1..close_brace];

    let mut fields: Vec<GiftStateField> = Vec::new();
    let mut invariants: Vec<String> = Vec::new();
    let mut transitions: Vec<GiftTransition> = Vec::new();

    let mut pos = 0usize;
    let len = inner.len();
    while pos < len {
        skip_ws_and_comments(inner, &mut pos);
        if pos >= len {
            break;
        }
        let slice = &inner[pos..];

        if strip_keyword(slice, "state").is_some()
            && let Some(rel_b) = find_top_level_char(slice, '{')
        {
            let sb = pos + rel_b;
            if let Some(eb) = find_matching_brace(inner, sb) {
                parse_state_fields(&inner[sb + 1..eb], &mut fields);
                pos = eb + 1;
                continue;
            }
        }

        if let Some(after_inv) =
            strip_keyword(slice, "invariant").or_else(|| strip_keyword(slice, "conserves"))
        {
            let line_end = find_line_end(inner, pos);
            let inv_text = after_inv
                .lines()
                .next()
                .unwrap_or("")
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            if !inv_text.is_empty() {
                invariants.push(inv_text.to_string());
            }
            pos = line_end;
            continue;
        }

        if (strip_keyword(slice, "on").is_some()
            || strip_keyword(slice, "transition").is_some()
            || strip_keyword(slice, "fn").is_some())
            && let Some((trans, next_pos)) = parse_transition_block(inner, pos)
        {
            transitions.push(trans);
            pos = next_pos;
            continue;
        }

        // Single-line field declaration directly inside `design { ... }`.
        let line_end = find_line_end(inner, pos);
        let line = inner[pos..line_end].split("//").next().unwrap_or("").trim();
        if let Some(field) = parse_single_field_line(line) {
            fields.push(field);
        }
        pos = line_end;
    }

    Some((
        GiftDesign {
            name: design_name.to_string(),
            fields,
            invariants,
            transitions,
        },
        close_brace + 1,
    ))
}

fn parse_state_fields(block: &str, out: &mut Vec<GiftStateField>) {
    for raw_line in block.lines() {
        let clean = raw_line.split("//").next().unwrap_or("").trim();
        if clean.is_empty() {
            continue;
        }
        for segment in clean.split(',') {
            let trimmed = segment.trim().trim_end_matches(';');
            if let Some(field) = parse_single_field_line(trimmed) {
                out.push(field);
            }
        }
    }
}

fn parse_single_field_line(line: &str) -> Option<GiftStateField> {
    let trimmed = line
        .trim()
        .trim_start_matches("pub ")
        .trim_start_matches("var ")
        .trim_start_matches("let ")
        .trim_end_matches(',')
        .trim_end_matches(';')
        .trim();
    let colon_idx = trimmed.find(':')?;
    let name = trimmed[..colon_idx].trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let after_colon = trimmed[colon_idx + 1..].trim();
    let (ty, default_val) = if let Some(eq_idx) = after_colon.find('=') {
        let ty_part = after_colon[..eq_idx].trim();
        let val_part = after_colon[eq_idx + 1..].trim();
        (
            ty_part.to_string(),
            if val_part.is_empty() {
                None
            } else {
                Some(val_part.to_string())
            },
        )
    } else {
        (after_colon.to_string(), None)
    };
    if ty.is_empty() {
        return None;
    }
    Some(GiftStateField {
        name: name.to_string(),
        ty,
        default_val,
    })
}

fn parse_transition_block(inner: &str, start: usize) -> Option<(GiftTransition, usize)> {
    let rest = &inner[start..];
    let brace_rel = find_top_level_char(rest, '{')?;
    let header = rest[..brace_rel].trim();
    let open_brace = start + brace_rel;
    let close_brace = find_matching_brace(inner, open_brace)?;
    let body = inner[open_brace + 1..close_brace].trim().to_string();

    let after_kw = strip_keyword(header, "on")
        .or_else(|| strip_keyword(header, "transition"))
        .or_else(|| strip_keyword(header, "fn"))?
        .trim();

    let (raw_name, params) = if let Some(paren_open) = after_kw.find('(') {
        let name = after_kw[..paren_open].trim();
        let paren_close = find_matching_delim(&after_kw[paren_open..], '(', ')')? + paren_open;
        let params = parse_param_list(&after_kw[paren_open + 1..paren_close]);
        (name, params)
    } else {
        (after_kw.split_whitespace().next().unwrap_or(""), Vec::new())
    };

    if raw_name.is_empty() {
        return None;
    }

    Some((
        GiftTransition {
            name: raw_name.to_string(),
            params,
            body,
        },
        close_brace + 1,
    ))
}

fn parse_param_list(raw: &str) -> Vec<GiftParam> {
    let mut params = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() || trimmed == "self" || trimmed == "&self" || trimmed == "&mut self" {
            continue;
        }
        if let Some(colon) = trimmed.find(':') {
            let name = trimmed[..colon].trim();
            let ty = trimmed[colon + 1..].trim();
            if !name.is_empty() && !ty.is_empty() {
                params.push(GiftParam {
                    name: name.to_string(),
                    ty: ty.to_string(),
                });
            }
        }
    }
    params
}
