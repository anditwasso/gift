// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Safe YAML 1.2 Core Schema deterministic parser and emitter:
//! - Rejects arbitrary custom/unsafe tags (`!tag`, `!!binary`, `!<...>`).
//! - Rejects cyclic or undefined aliases (`&a` / `*a`) and alias amplification bombs.
//! - Rejects non-finite float ambiguity (`.inf`, `+.inf`, `-.inf`, `.nan`, `.NaN`).
//! - Uses YAML 1.2 Core Schema scalar typing (zero YAML 1.1 `yes`/`no`/`0123` traps).
//! - Emits deterministic sorted `BTreeMap` YAML that round-trips cleanly.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Write as _};

use crate::protocol_constants::{BUF_CAP_4K, BUF_CAP_64K};

const ERR_YAML_SYNTAX: &str = "E-CODEC-YAML-SYNTAX";
const ERR_YAML_ARBITRARY_TAG: &str = "E-CODEC-YAML-ARBITRARY-TAG";
const ERR_YAML_CYCLIC_ALIAS: &str = "E-CODEC-YAML-CYCLIC-ALIAS";
const ERR_YAML_UNDEFINED_ALIAS: &str = "E-CODEC-YAML-UNDEFINED-ALIAS";
const ERR_YAML_NON_FINITE: &str = "E-CODEC-YAML-NON-FINITE";
const ERR_YAML_DUPLICATE_KEY: &str = "E-CODEC-YAML-DUPLICATE-KEY";
const ERR_YAML_LIMIT_EXCEEDED: &str = "E-CODEC-YAML-LIMIT-EXCEEDED";

/// Structured error returned by safe YAML 1.2 parsing and emission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YamlError {
    pub code: &'static str,
    pub message: String,
}

impl YamlError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for YamlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for YamlError {}

/// Safe deterministic YAML 1.2 value domain (zero floats, ordered maps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YamlValue {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Seq(Vec<YamlValue>),
    Map(BTreeMap<String, YamlValue>),
}

/// Hard safety limits for safe YAML 1.2 parsing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YamlLimits {
    pub max_depth: usize,
    pub max_nodes: usize,
    pub max_bytes: usize,
}

impl Default for YamlLimits {
    fn default() -> Self {
        Self {
            max_depth: 64,
            max_nodes: BUF_CAP_4K,
            max_bytes: BUF_CAP_64K,
        }
    }
}

#[derive(Debug, Clone)]
enum CoreTag {
    Null,
    Bool,
    Int,
    Str,
    Seq,
    Map,
}

struct ParserState {
    anchors: BTreeMap<String, YamlValue>,
    active_anchors: BTreeSet<String>,
    nodes: usize,
    limits: YamlLimits,
}

impl ParserState {
    fn bump_node(&mut self) -> Result<(), YamlError> {
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return Err(YamlError::new(
                ERR_YAML_LIMIT_EXCEEDED,
                format!(
                    "YAML node count exceeds max_nodes {}",
                    self.limits.max_nodes
                ),
            ));
        }
        Ok(())
    }

    fn count_subtree(&mut self, val: &YamlValue) -> Result<(), YamlError> {
        self.bump_node()?;
        match val {
            YamlValue::Seq(items) => {
                for item in items {
                    self.count_subtree(item)?;
                }
            }
            YamlValue::Map(entries) => {
                for v in entries.values() {
                    self.count_subtree(v)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Parses a single YAML 1.2 Core Schema document under strict safety guards.
pub fn parse_yaml_safe(src: &str, limits: &YamlLimits) -> Result<YamlValue, YamlError> {
    if src.len() > limits.max_bytes {
        return Err(YamlError::new(
            ERR_YAML_LIMIT_EXCEEDED,
            format!(
                "YAML input {} bytes exceeds max_bytes {}",
                src.len(),
                limits.max_bytes
            ),
        ));
    }

    let raw_lines: Vec<&str> = src.lines().collect();
    let mut lines: Vec<(usize, &str)> = Vec::with_capacity(raw_lines.len());
    let mut started = false;
    for raw in raw_lines {
        let trimmed_end = raw.trim_end_matches('\r');
        let cleaned = strip_yaml_comment(trimmed_end);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !started && trimmed == "---" {
            started = true;
            continue;
        }
        if trimmed == "..." {
            break;
        }
        if trimmed == "---" {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "multiple YAML documents in one stream are not supported",
            ));
        }
        let indent = trimmed_end.bytes().take_while(|&b| b == b' ').count();
        if trimmed_end.starts_with('\t') {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "tabs cannot be used for YAML indentation",
            ));
        }
        lines.push((indent, trimmed_end.get(indent..).unwrap_or("")));
    }

    if lines.is_empty() {
        return Ok(YamlValue::Null);
    }

    let mut ctx = BlockCtx {
        lines: &lines,
        idx: 0,
        depth: 0,
        state: ParserState {
            anchors: BTreeMap::new(),
            active_anchors: BTreeSet::new(),
            nodes: 0,
            limits: *limits,
        },
    };
    let first_indent = lines.first().map_or(0, |(ind, _)| *ind);
    let val = parse_block_node(&mut ctx, first_indent)?;
    if ctx.idx < lines.len() {
        return Err(YamlError::new(
            ERR_YAML_SYNTAX,
            "unexpected trailing YAML content at inconsistent indentation",
        ));
    }
    Ok(val)
}

fn strip_yaml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                if bytes.get(idx + 1) == Some(&b'\'') {
                    continue;
                }
                in_single = false;
            }
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'#' if idx == 0 || bytes.get(idx.saturating_sub(1)) == Some(&b' ') => {
                return line.get(..idx).unwrap_or("");
            }
            _ => {}
        }
    }
    line
}

struct BlockCtx<'a> {
    lines: &'a [(usize, &'a str)],
    idx: usize,
    depth: usize,
    state: ParserState,
}

fn parse_block_node(
    ctx: &mut BlockCtx<'_>,
    expected_indent: usize,
) -> Result<YamlValue, YamlError> {
    if ctx.depth > ctx.state.limits.max_depth {
        return Err(YamlError::new(
            ERR_YAML_LIMIT_EXCEEDED,
            format!(
                "YAML depth {} exceeds max_depth {}",
                ctx.depth, ctx.state.limits.max_depth
            ),
        ));
    }
    let Some(&(indent, content)) = ctx.lines.get(ctx.idx) else {
        return Ok(YamlValue::Null);
    };
    if indent < expected_indent {
        return Ok(YamlValue::Null);
    }

    let cleaned = strip_yaml_comment(content).trim();
    if is_seq_item(cleaned) {
        parse_block_seq(ctx, indent)
    } else if find_unquoted_colon(cleaned).is_some() {
        parse_block_map(ctx, indent)
    } else {
        ctx.idx += 1;
        parse_inline_value(cleaned, ctx.depth, &mut ctx.state)
    }
}

fn is_seq_item(trimmed: &str) -> bool {
    trimmed == "-" || trimmed.starts_with("- ")
}

fn parse_block_seq(ctx: &mut BlockCtx<'_>, seq_indent: usize) -> Result<YamlValue, YamlError> {
    ctx.state.bump_node()?;
    let mut items = Vec::new();
    while let Some(&(indent, raw)) = ctx.lines.get(ctx.idx) {
        if indent < seq_indent {
            break;
        }
        if indent > seq_indent {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "unexpected indentation inside YAML sequence",
            ));
        }
        let cleaned = strip_yaml_comment(raw).trim();
        if !is_seq_item(cleaned) {
            break;
        }
        let after_dash = cleaned.strip_prefix('-').unwrap_or("").trim_start();
        ctx.idx += 1;
        if after_dash.is_empty() {
            if let Some(&(next_indent, _)) = ctx.lines.get(ctx.idx)
                && next_indent > seq_indent
            {
                ctx.depth += 1;
                let item = parse_block_node(ctx, next_indent)?;
                ctx.depth -= 1;
                items.push(item);
            } else {
                items.push(YamlValue::Null);
            }
        } else if let Some(colon_pos) = find_unquoted_colon(after_dash) {
            let mut map = BTreeMap::new();
            let item_indent = seq_indent + 2;
            ctx.depth += 1;
            parse_map_kv_into(ctx, (after_dash, colon_pos), item_indent, &mut map)?;
            while let Some(&(next_ind, next_raw)) = ctx.lines.get(ctx.idx) {
                if next_ind < item_indent {
                    break;
                }
                if next_ind > item_indent {
                    return Err(YamlError::new(
                        ERR_YAML_SYNTAX,
                        "inconsistent compact sequence-map indentation",
                    ));
                }
                let next_clean = strip_yaml_comment(next_raw).trim();
                let Some(pos) = find_unquoted_colon(next_clean) else {
                    break;
                };
                ctx.idx += 1;
                parse_map_kv_into(ctx, (next_clean, pos), item_indent, &mut map)?;
            }
            ctx.depth -= 1;
            items.push(YamlValue::Map(map));
        } else {
            items.push(parse_inline_value(
                after_dash,
                ctx.depth + 1,
                &mut ctx.state,
            )?);
        }
    }
    Ok(YamlValue::Seq(items))
}

fn parse_block_map(ctx: &mut BlockCtx<'_>, map_indent: usize) -> Result<YamlValue, YamlError> {
    ctx.state.bump_node()?;
    let mut map = BTreeMap::new();
    while let Some(&(indent, raw)) = ctx.lines.get(ctx.idx) {
        if indent < map_indent {
            break;
        }
        if indent > map_indent {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "unexpected indentation in YAML mapping",
            ));
        }
        let cleaned = strip_yaml_comment(raw).trim();
        if is_seq_item(cleaned) {
            break;
        }
        let Some(colon_pos) = find_unquoted_colon(cleaned) else {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "expected 'key: value' inside YAML mapping",
            ));
        };
        ctx.idx += 1;
        ctx.depth += 1;
        parse_map_kv_into(ctx, (cleaned, colon_pos), map_indent, &mut map)?;
        ctx.depth -= 1;
    }
    Ok(YamlValue::Map(map))
}

fn parse_map_kv_into(
    ctx: &mut BlockCtx<'_>,
    line_and_colon: (&str, usize),
    parent_indent: usize,
    map: &mut BTreeMap<String, YamlValue>,
) -> Result<(), YamlError> {
    let (line, colon_pos) = line_and_colon;
    let raw_key = line.get(..colon_pos).unwrap_or("").trim();
    let key = parse_yaml_key(raw_key)?;
    let raw_val = line.get(colon_pos + 1..).unwrap_or("").trim();

    let (anchor_opt, tag_opt, rest) = peel_anchor_and_tag(raw_val)?;
    if let Some(ref anchor_name) = anchor_opt
        && !ctx.state.active_anchors.insert(anchor_name.clone())
    {
        return Err(YamlError::new(
            ERR_YAML_CYCLIC_ALIAS,
            format!("cyclic YAML anchor '&{anchor_name}'"),
        ));
    }

    let val = if rest.is_empty() {
        if let Some(&(next_indent, next_raw)) = ctx.lines.get(ctx.idx) {
            let next_clean = strip_yaml_comment(next_raw).trim();
            if next_indent > parent_indent
                || (next_indent == parent_indent && is_seq_item(next_clean))
            {
                let parsed = parse_block_node(ctx, next_indent)?;
                apply_core_tag(tag_opt, parsed)?
            } else {
                apply_core_tag(tag_opt, YamlValue::Null)?
            }
        } else {
            apply_core_tag(tag_opt, YamlValue::Null)?
        }
    } else {
        let parsed = parse_inline_value_core(rest, ctx.depth, &mut ctx.state)?;
        apply_core_tag(tag_opt, parsed)?
    };

    if let Some(anchor_name) = anchor_opt {
        ctx.state.active_anchors.remove(&anchor_name);
        ctx.state.anchors.insert(anchor_name, val.clone());
    }

    if map.insert(key.clone(), val).is_some() {
        return Err(YamlError::new(
            ERR_YAML_DUPLICATE_KEY,
            format!("duplicate YAML mapping key '{key}'"),
        ));
    }
    Ok(())
}

fn parse_yaml_key(raw: &str) -> Result<String, YamlError> {
    if raw.is_empty() {
        return Err(YamlError::new(ERR_YAML_SYNTAX, "empty YAML mapping key"));
    }
    if raw.starts_with('"') {
        return parse_double_quoted(raw);
    }
    if raw.starts_with('\'') {
        return parse_single_quoted(raw);
    }
    if raw.starts_with('*') || raw.starts_with('&') || raw.starts_with('!') {
        return Err(YamlError::new(
            ERR_YAML_SYNTAX,
            "mapping keys cannot use tags, anchors, or aliases",
        ));
    }
    Ok(raw.to_string())
}

fn peel_anchor_and_tag(mut s: &str) -> Result<(Option<String>, Option<CoreTag>, &str), YamlError> {
    let mut anchor: Option<String> = None;
    let mut tag: Option<CoreTag> = None;

    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix('&') {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let name = rest.get(..end).unwrap_or("");
            if name.is_empty() {
                return Err(YamlError::new(ERR_YAML_SYNTAX, "empty YAML anchor name"));
            }
            anchor = Some(name.to_string());
            s = rest.get(end..).unwrap_or("");
        } else if s.starts_with('!') {
            let end = s.find(char::is_whitespace).unwrap_or(s.len());
            let raw_tag = s.get(..end).unwrap_or("");
            let parsed = match raw_tag {
                "!!null" => CoreTag::Null,
                "!!bool" => CoreTag::Bool,
                "!!int" => CoreTag::Int,
                "!!str" => CoreTag::Str,
                "!!seq" => CoreTag::Seq,
                "!!map" => CoreTag::Map,
                _ => {
                    return Err(YamlError::new(
                        ERR_YAML_ARBITRARY_TAG,
                        format!("arbitrary or unsafe YAML tag '{raw_tag}' is forbidden"),
                    ));
                }
            };
            tag = Some(parsed);
            s = s.get(end..).unwrap_or("");
        } else {
            break;
        }
    }
    Ok((anchor, tag, s.trim_start()))
}

fn apply_core_tag(tag: Option<CoreTag>, val: YamlValue) -> Result<YamlValue, YamlError> {
    let Some(t) = tag else {
        return Ok(val);
    };
    let ok = matches!(
        (&t, &val),
        (CoreTag::Null, YamlValue::Null)
            | (CoreTag::Bool, YamlValue::Bool(_))
            | (CoreTag::Int, YamlValue::Int(_))
            | (CoreTag::Str, YamlValue::Str(_))
            | (CoreTag::Seq, YamlValue::Seq(_))
            | (CoreTag::Map, YamlValue::Map(_))
    );
    if ok {
        Ok(val)
    } else {
        Err(YamlError::new(
            ERR_YAML_ARBITRARY_TAG,
            "YAML value does not match explicit Core Schema tag",
        ))
    }
}

fn parse_inline_value(
    raw: &str,
    depth: usize,
    state: &mut ParserState,
) -> Result<YamlValue, YamlError> {
    let (anchor_opt, tag_opt, rest) = peel_anchor_and_tag(raw)?;
    if let Some(ref anchor_name) = anchor_opt
        && !state.active_anchors.insert(anchor_name.clone())
    {
        return Err(YamlError::new(
            ERR_YAML_CYCLIC_ALIAS,
            format!("cyclic YAML anchor '&{anchor_name}'"),
        ));
    }
    let parsed = parse_inline_value_core(rest, depth, state)?;
    let tagged = apply_core_tag(tag_opt, parsed)?;
    if let Some(anchor_name) = anchor_opt {
        state.active_anchors.remove(&anchor_name);
        state.anchors.insert(anchor_name, tagged.clone());
    }
    Ok(tagged)
}

fn parse_inline_value_core(
    s: &str,
    depth: usize,
    state: &mut ParserState,
) -> Result<YamlValue, YamlError> {
    if depth > state.limits.max_depth {
        return Err(YamlError::new(
            ERR_YAML_LIMIT_EXCEEDED,
            format!(
                "YAML depth {depth} exceeds max_depth {}",
                state.limits.max_depth
            ),
        ));
    }
    let s = s.trim();
    if let Some(alias_name) = s.strip_prefix('*') {
        if alias_name.is_empty() || alias_name.contains(char::is_whitespace) {
            return Err(YamlError::new(ERR_YAML_SYNTAX, "malformed YAML alias"));
        }
        if state.active_anchors.contains(alias_name) {
            return Err(YamlError::new(
                ERR_YAML_CYCLIC_ALIAS,
                format!("cyclic YAML alias '*{alias_name}'"),
            ));
        }
        let target = state.anchors.get(alias_name).cloned().ok_or_else(|| {
            YamlError::new(
                ERR_YAML_UNDEFINED_ALIAS,
                format!("undefined YAML alias '*{alias_name}'"),
            )
        })?;
        state.count_subtree(&target)?;
        return Ok(target);
    }

    state.bump_node()?;
    if s.is_empty() {
        return Ok(YamlValue::Null);
    }
    if s.starts_with('"') {
        return Ok(YamlValue::Str(parse_double_quoted(s)?));
    }
    if s.starts_with('\'') {
        return Ok(YamlValue::Str(parse_single_quoted(s)?));
    }
    if s.starts_with('[') {
        return parse_flow_seq(s, depth + 1, state);
    }
    if s.starts_with('{') {
        return parse_flow_map(s, depth + 1, state);
    }
    parse_core_plain_scalar(s)
}

fn parse_core_plain_scalar(s: &str) -> Result<YamlValue, YamlError> {
    if matches!(s, "null" | "Null" | "NULL" | "~") {
        return Ok(YamlValue::Null);
    }
    if matches!(s, "true" | "True" | "TRUE") {
        return Ok(YamlValue::Bool(true));
    }
    if matches!(s, "false" | "False" | "FALSE") {
        return Ok(YamlValue::Bool(false));
    }
    if matches!(
        s.to_ascii_lowercase().as_str(),
        ".inf" | "+.inf" | "-.inf" | ".nan" | "+.nan" | "-.nan"
    ) {
        return Err(YamlError::new(
            ERR_YAML_NON_FINITE,
            format!("non-finite YAML float literal '{s}' is forbidden"),
        ));
    }
    if let Some(hex) = s.strip_prefix("0x") {
        if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let n = i64::from_str_radix(hex, 16)
                .map_err(|_| YamlError::new(ERR_YAML_SYNTAX, "YAML hex integer overflow"))?;
            return Ok(YamlValue::Int(n));
        }
    } else if let Some(oct) = s.strip_prefix("0o")
        && !oct.is_empty()
        && oct.bytes().all(|b| matches!(b, b'0'..=b'7'))
    {
        let n = i64::from_str_radix(oct, 8)
            .map_err(|_| YamlError::new(ERR_YAML_SYNTAX, "YAML octal integer overflow"))?;
        return Ok(YamlValue::Int(n));
    }

    let unsigned = s
        .strip_prefix('+')
        .or_else(|| s.strip_prefix('-'))
        .unwrap_or(s);
    if !unsigned.is_empty() && unsigned.bytes().all(|b| b.is_ascii_digit()) {
        let n: i64 = s
            .parse()
            .map_err(|_| YamlError::new(ERR_YAML_SYNTAX, "YAML integer overflow"))?;
        return Ok(YamlValue::Int(n));
    }

    Ok(YamlValue::Str(s.to_string()))
}

fn parse_single_quoted(s: &str) -> Result<String, YamlError> {
    let inner = s
        .strip_prefix('\'')
        .and_then(|r| r.strip_suffix('\''))
        .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "unterminated single-quoted YAML string"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
            } else {
                return Err(YamlError::new(
                    ERR_YAML_SYNTAX,
                    "unescaped single quote inside single-quoted YAML string",
                ));
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn parse_double_quoted(s: &str) -> Result<String, YamlError> {
    let inner = s
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "unterminated double-quoted YAML string"))?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let esc = chars
            .next()
            .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "trailing backslash in YAML string"))?;
        match esc {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            '/' => out.push('/'),
            '0' => out.push('\0'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            ' ' => out.push(' '),
            'u' => {
                let mut hex = String::with_capacity(4);
                for _ in 0..4 {
                    let h = chars.next().ok_or_else(|| {
                        YamlError::new(ERR_YAML_SYNTAX, "truncated \\uXXXX escape")
                    })?;
                    hex.push(h);
                }
                let cp = u32::from_str_radix(&hex, 16)
                    .map_err(|_| YamlError::new(ERR_YAML_SYNTAX, "invalid \\uXXXX hex"))?;
                let ch = char::from_u32(cp)
                    .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "invalid Unicode scalar"))?;
                out.push(ch);
            }
            other => {
                return Err(YamlError::new(
                    ERR_YAML_SYNTAX,
                    format!("unsupported YAML escape '\\{other}'"),
                ));
            }
        }
    }
    Ok(out)
}

fn parse_flow_seq(s: &str, depth: usize, state: &mut ParserState) -> Result<YamlValue, YamlError> {
    let inner = s
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
        .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "unterminated YAML flow sequence"))?
        .trim();
    if inner.is_empty() {
        return Ok(YamlValue::Seq(Vec::new()));
    }
    let parts = split_flow_items(inner)?;
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        out.push(parse_inline_value(part, depth, state)?);
    }
    Ok(YamlValue::Seq(out))
}

fn parse_flow_map(s: &str, depth: usize, state: &mut ParserState) -> Result<YamlValue, YamlError> {
    let inner = s
        .strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .ok_or_else(|| YamlError::new(ERR_YAML_SYNTAX, "unterminated YAML flow mapping"))?
        .trim();
    if inner.is_empty() {
        return Ok(YamlValue::Map(BTreeMap::new()));
    }
    let parts = split_flow_items(inner)?;
    let mut map = BTreeMap::new();
    for part in parts {
        let Some(colon_pos) = find_unquoted_colon(part) else {
            return Err(YamlError::new(
                ERR_YAML_SYNTAX,
                "expected 'key: value' in YAML flow mapping",
            ));
        };
        let key = parse_yaml_key(part.get(..colon_pos).unwrap_or("").trim())?;
        let val = parse_inline_value(part.get(colon_pos + 1..).unwrap_or("").trim(), depth, state)?;
        if map.insert(key.clone(), val).is_some() {
            return Err(YamlError::new(
                ERR_YAML_DUPLICATE_KEY,
                format!("duplicate key '{key}' in flow mapping"),
            ));
        }
    }
    Ok(YamlValue::Map(map))
}

fn split_flow_items(inner: &str) -> Result<Vec<&str>, YamlError> {
    let bytes = inner.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                if bytes.get(idx + 1) == Some(&b'\'') {
                    continue;
                }
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'[' | b'{' => depth += 1,
            b']' | b'}' => {
                if depth == 0 {
                    return Err(YamlError::new(ERR_YAML_SYNTAX, "unbalanced flow bracket"));
                }
                depth -= 1;
            }
            b',' if depth == 0 => {
                let item = inner.get(start..idx).unwrap_or("").trim();
                if item.is_empty() {
                    return Err(YamlError::new(
                        ERR_YAML_SYNTAX,
                        "empty flow collection item",
                    ));
                }
                parts.push(item);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if depth != 0 || in_single || in_double {
        return Err(YamlError::new(
            ERR_YAML_SYNTAX,
            "unterminated flow collection",
        ));
    }
    let tail = inner.get(start..).unwrap_or("").trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    Ok(parts)
}

fn find_unquoted_colon(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut bracket_depth = 0usize;

    for (idx, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
            continue;
        }
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            continue;
        }
        match b {
            b'"' => in_double = true,
            b'\'' => in_single = true,
            b'[' | b'{' => bracket_depth += 1,
            b']' | b'}' => bracket_depth = bracket_depth.saturating_sub(1),
            b':' if bracket_depth == 0 => {
                let next = bytes.get(idx + 1).copied();
                if next.is_none() || matches!(next, Some(b' ' | b'\t')) {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

/// Deterministically emits a [`YamlValue`] into canonical YAML 1.2 Core Schema text.
pub fn emit_yaml(val: &YamlValue) -> Result<String, YamlError> {
    let mut out = String::new();
    emit_node(val, 0, &mut out)?;
    if !out.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

fn emit_node(val: &YamlValue, indent: usize, out: &mut String) -> Result<(), YamlError> {
    match val {
        YamlValue::Null => out.push_str("null"),
        YamlValue::Bool(true) => out.push_str("true"),
        YamlValue::Bool(false) => out.push_str("false"),
        YamlValue::Int(n) => {
            let _ = write!(out, "{n}");
        }
        YamlValue::Str(s) => emit_yaml_str(s, out),
        YamlValue::Seq(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                    push_indent(indent, out);
                }
                match item {
                    YamlValue::Seq(inner) if !inner.is_empty() => {
                        out.push_str("-\n");
                        push_indent(indent + 2, out);
                        emit_node(item, indent + 2, out)?;
                    }
                    YamlValue::Map(inner) if !inner.is_empty() => {
                        out.push_str("-\n");
                        push_indent(indent + 2, out);
                        emit_node(item, indent + 2, out)?;
                    }
                    _ => {
                        out.push_str("- ");
                        emit_node(item, indent + 2, out)?;
                    }
                }
            }
        }
        YamlValue::Map(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                    push_indent(indent, out);
                }
                emit_yaml_key(k, out);
                match v {
                    YamlValue::Seq(items) if !items.is_empty() => {
                        out.push_str(":\n");
                        push_indent(indent + 2, out);
                        emit_node(v, indent + 2, out)?;
                    }
                    YamlValue::Map(sub) if !sub.is_empty() => {
                        out.push_str(":\n");
                        push_indent(indent + 2, out);
                        emit_node(v, indent + 2, out)?;
                    }
                    _ => {
                        out.push_str(": ");
                        emit_node(v, indent + 2, out)?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn push_indent(spaces: usize, out: &mut String) {
    for _ in 0..spaces {
        out.push(' ');
    }
}

fn needs_quotes(s: &str) -> bool {
    if s.is_empty() || s.starts_with(' ') || s.ends_with(' ') {
        return true;
    }
    if matches!(
        s,
        "null" | "Null" | "NULL" | "~" | "true" | "True" | "TRUE" | "false" | "False" | "FALSE"
    ) {
        return true;
    }
    if matches!(
        s.to_ascii_lowercase().as_str(),
        ".inf" | "+.inf" | "-.inf" | ".nan" | "+.nan" | "-.nan"
    ) {
        return true;
    }
    if s.starts_with("0x")
        || s.starts_with("0o")
        || s.parse::<i64>().is_ok()
        || s.starts_with([
            '-', '?', ':', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', '[', '{', '#',
        ])
    {
        return true;
    }
    s.contains(": ") || s.contains(" #") || s.chars().any(|c| c.is_control())
}

fn emit_yaml_key(k: &str, out: &mut String) {
    if needs_quotes(k) || k.contains(':') {
        emit_double_quoted(k, out);
    } else {
        out.push_str(k);
    }
}

fn emit_yaml_str(s: &str, out: &mut String) {
    if needs_quotes(s) {
        emit_double_quoted(s, out);
    } else {
        out.push_str(s);
    }
}

fn emit_double_quoted(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\0' => out.push_str("\\0"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_core_schema_types_and_roundtrips_deterministically() {
        let doc = r#"
---
flag: true
quoted_bool: "true"
nothing: null
port: 8080
hex_mask: 0xff
tags:
  - alpha
  - "null"
nested:
  empty_seq: []
  empty_map: {}
"#;
        let parsed = parse_yaml_safe(doc, &YamlLimits::default()).expect("parse safe yaml");
        let emitted = emit_yaml(&parsed).expect("emit yaml");
        let reparsed = parse_yaml_safe(&emitted, &YamlLimits::default()).expect("reparse");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn rejects_arbitrary_tags_cyclic_aliases_and_non_finite_floats() {
        assert_eq!(
            parse_yaml_safe("payload: !custom foo\n", &YamlLimits::default())
                .unwrap_err()
                .code,
            ERR_YAML_ARBITRARY_TAG
        );
        assert_eq!(
            parse_yaml_safe("x: &loop\n  self: *loop\n", &YamlLimits::default())
                .unwrap_err()
                .code,
            ERR_YAML_CYCLIC_ALIAS
        );
        assert_eq!(
            parse_yaml_safe("x: *missing\n", &YamlLimits::default())
                .unwrap_err()
                .code,
            ERR_YAML_UNDEFINED_ALIAS
        );
        assert_eq!(
            parse_yaml_safe("val: .NaN\n", &YamlLimits::default())
                .unwrap_err()
                .code,
            ERR_YAML_NON_FINITE
        );
        assert_eq!(
            parse_yaml_safe("val: -.inf\n", &YamlLimits::default())
                .unwrap_err()
                .code,
            ERR_YAML_NON_FINITE
        );
    }
}
