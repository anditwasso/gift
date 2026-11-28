//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::{DependencySpec, ManifestError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TomlValue {
    Str(String),
    Bool(bool),
    Int(u64),
    Array(Vec<String>),
    InlineTable(BTreeMap<String, TomlValue>),
}

pub(super) fn build_dependency_spec(
    name: &str,
    value: TomlValue,
    line_no: usize,
) -> Result<DependencySpec, ManifestError> {
    match value {
        TomlValue::Str(version) => {
            if version.trim().is_empty() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("dependency '{name}' version cannot be empty"),
                ));
            }
            Ok(DependencySpec {
                name: name.to_string(),
                version: Some(version),
                path: None,
                optional: false,
                features: Vec::new(),
            })
        }
        TomlValue::InlineTable(table) => {
            let mut version: Option<String> = None;
            let mut path: Option<String> = None;
            let mut optional = false;
            let mut features: Vec<String> = Vec::new();

            for (field, field_val) in table {
                match field.as_str() {
                    "version" => {
                        version = Some(expect_non_empty_string(
                            field_val,
                            &format!("dependencies.{name}.version"),
                            line_no,
                        )?);
                    }
                    "path" => {
                        path = Some(expect_non_empty_string(
                            field_val,
                            &format!("dependencies.{name}.path"),
                            line_no,
                        )?);
                    }
                    "optional" => {
                        optional = expect_bool(
                            field_val,
                            &format!("dependencies.{name}.optional"),
                            line_no,
                        )?;
                    }
                    "features" => {
                        features = expect_unique_non_empty_array(
                            field_val,
                            &format!("dependencies.{name}.features"),
                            line_no,
                        )?;
                    }
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unknown key '{other}' in dependency '{name}'"),
                        ));
                    }
                }
            }

            if version.is_none() && path.is_none() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("dependency '{name}' must specify at least 'version' or 'path'"),
                ));
            }

            Ok(DependencySpec {
                name: name.to_string(),
                version,
                path,
                optional,
                features,
            })
        }
        _ => Err(ManifestError::parse(
            line_no,
            format!("dependency '{name}' must be a version string or inline table"),
        )),
    }
}

pub(super) fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;

    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return &line[..idx],
                _ => {}
            }
        }
    }
    line
}

pub(super) fn split_key_value(line: &str, line_no: usize) -> Result<(&str, &str), ManifestError> {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;

    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '=' => {
                    let key = line[..idx].trim();
                    let val = line[idx + 1..].trim();
                    if key.is_empty() {
                        return Err(ManifestError::parse(line_no, "empty key before '='"));
                    }
                    if val.is_empty() {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("missing value for key '{key}'"),
                        ));
                    }
                    return Ok((key, val));
                }
                _ => {}
            }
        }
    }

    Err(ManifestError::parse(
        line_no,
        format!("expected 'key = value' assignment, got '{line}'"),
    ))
}

pub(super) fn parse_key_name(raw: &str, line_no: usize) -> Result<String, ManifestError> {
    if raw.is_empty() {
        return Err(ManifestError::parse(line_no, "empty key name"));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        let parsed = parse_string_literal(raw, line_no)?;
        if parsed.is_empty() {
            return Err(ManifestError::parse(line_no, "quoted key cannot be empty"));
        }
        return Ok(parsed);
    }
    if raw
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        Ok(raw.to_string())
    } else {
        Err(ManifestError::parse(
            line_no,
            format!("invalid bare key '{raw}'"),
        ))
    }
}

pub(super) fn has_unclosed_delimiters(raw: &str) -> bool {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut brackets: i32 = 0;
    let mut braces: i32 = 0;

    for ch in raw.chars() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '[' => brackets += 1,
                ']' => brackets -= 1,
                '{' => braces += 1,
                '}' => braces -= 1,
                _ => {}
            }
        }
    }

    brackets > 0 || braces > 0
}

pub(super) fn parse_toml_value(raw: &str, line_no: usize) -> Result<TomlValue, ManifestError> {
    if raw.is_empty() {
        return Err(ManifestError::parse(line_no, "empty value"));
    }
    if raw == "true" {
        return Ok(TomlValue::Bool(true));
    }
    if raw == "false" {
        return Ok(TomlValue::Bool(false));
    }
    if raw.starts_with('"') || raw.starts_with('\'') {
        return Ok(TomlValue::Str(parse_string_literal(raw, line_no)?));
    }
    if raw.starts_with('[') {
        if !raw.ends_with(']') {
            return Err(ManifestError::parse(line_no, "unterminated array literal"));
        }
        let inner = raw[1..raw.len() - 1].trim();
        if inner.is_empty() {
            return Ok(TomlValue::Array(Vec::new()));
        }
        let parts = split_top_level(inner, ',', line_no)?;
        let mut items = Vec::with_capacity(parts.len());
        for part in parts {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            items.push(parse_string_literal(trimmed, line_no)?);
        }
        return Ok(TomlValue::Array(items));
    }
    if raw.starts_with('{') {
        if !raw.ends_with('}') {
            return Err(ManifestError::parse(
                line_no,
                "unterminated inline table literal",
            ));
        }
        let inner = raw[1..raw.len() - 1].trim();
        let mut map = BTreeMap::new();
        if inner.is_empty() {
            return Ok(TomlValue::InlineTable(map));
        }
        let parts = split_top_level(inner, ',', line_no)?;
        for part in parts {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (k_raw, v_raw) = split_key_value(trimmed, line_no)?;
            let k = parse_key_name(k_raw, line_no)?;
            if map.contains_key(&k) {
                return Err(ManifestError::parse(
                    line_no,
                    format!("duplicate key '{k}' in inline table"),
                ));
            }
            let v = parse_toml_value(v_raw, line_no)?;
            map.insert(k, v);
        }
        return Ok(TomlValue::InlineTable(map));
    }

    if raw.starts_with(|c: char| c.is_ascii_digit()) {
        return Ok(TomlValue::Int(parse_u64_literal(raw, line_no)?));
    }

    Err(ManifestError::parse(
        line_no,
        format!("unsupported value syntax '{raw}'"),
    ))
}

fn parse_u64_literal(raw: &str, line_no: usize) -> Result<u64, ManifestError> {
    if raw.is_empty() || raw.starts_with('_') || raw.ends_with('_') || raw.contains("__") {
        return Err(ManifestError::parse(
            line_no,
            format!("invalid integer literal '{raw}'"),
        ));
    }
    let mut digits = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if ch == '_' {
            continue;
        } else {
            return Err(ManifestError::parse(
                line_no,
                format!("invalid integer literal '{raw}'"),
            ));
        }
    }
    if digits.is_empty() {
        return Err(ManifestError::parse(
            line_no,
            format!("invalid integer literal '{raw}'"),
        ));
    }
    digits.parse::<u64>().map_err(|_| {
        ManifestError::parse(line_no, format!("integer literal '{raw}' out of u64 range"))
    })
}

pub(super) fn ensure_unique_limit_key(
    seen: &mut BTreeSet<(String, String)>,
    section: &str,
    key: &str,
    line_no: usize,
) -> Result<(), ManifestError> {
    if !seen.insert((section.to_string(), key.to_string())) {
        return Err(ManifestError::parse(
            line_no,
            format!("duplicate key '{key}' in [{section}]"),
        ));
    }
    Ok(())
}

fn split_top_level(
    input: &str,
    delimiter: char,
    line_no: usize,
) -> Result<Vec<&str>, ManifestError> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut brackets: i32 = 0;
    let mut braces: i32 = 0;

    for (idx, ch) in input.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '[' => brackets += 1,
                ']' => {
                    brackets -= 1;
                    if brackets < 0 {
                        return Err(ManifestError::parse(line_no, "unexpected ']'"));
                    }
                }
                '{' => braces += 1,
                '}' => {
                    braces -= 1;
                    if braces < 0 {
                        return Err(ManifestError::parse(line_no, "unexpected '}'"));
                    }
                }
                c if c == delimiter && brackets == 0 && braces == 0 => {
                    parts.push(&input[start..idx]);
                    start = idx + ch.len_utf8();
                }
                _ => {}
            }
        }
    }

    if in_double || in_single || brackets != 0 || braces != 0 {
        return Err(ManifestError::parse(
            line_no,
            "unbalanced quotes, brackets, or braces",
        ));
    }

    parts.push(&input[start..]);
    Ok(parts)
}

pub(super) fn parse_string_literal(raw: &str, line_no: usize) -> Result<String, ManifestError> {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                let next = chars.next().ok_or_else(|| {
                    ManifestError::parse(line_no, "trailing backslash in string literal")
                })?;
                match next {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => {
                        return Err(ManifestError::parse(
                            line_no,
                            format!("unsupported escape sequence '\\{other}'"),
                        ));
                    }
                }
            } else if ch == '"' {
                return Err(ManifestError::parse(
                    line_no,
                    "unescaped quote inside string literal",
                ));
            } else {
                out.push(ch);
            }
        }
        Ok(out)
    } else if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        let inner = &raw[1..raw.len() - 1];
        if inner.contains('\'') {
            return Err(ManifestError::parse(
                line_no,
                "single quote inside literal string",
            ));
        }
        Ok(inner.to_string())
    } else {
        Err(ManifestError::parse(
            line_no,
            format!("expected quoted string literal, got '{raw}'"),
        ))
    }
}

pub(super) fn expect_string(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<String, ManifestError> {
    match value {
        TomlValue::Str(s) => Ok(s),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected string for '{field}'"),
        )),
    }
}

pub(super) fn expect_non_empty_string(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<String, ManifestError> {
    let s = expect_string(value, field, line_no)?;
    if s.trim().is_empty() {
        return Err(ManifestError::parse(
            line_no,
            format!("'{field}' cannot be empty"),
        ));
    }
    Ok(s)
}

pub(super) fn expect_bool(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<bool, ManifestError> {
    match value {
        TomlValue::Bool(b) => Ok(b),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected boolean for '{field}'"),
        )),
    }
}

pub(super) fn expect_u64(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<u64, ManifestError> {
    match value {
        TomlValue::Int(n) => Ok(n),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected unsigned integer for '{field}'"),
        )),
    }
}

pub(super) fn expect_u32(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<u32, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    u32::try_from(n).map_err(|_| {
        ManifestError::parse(
            line_no,
            format!("integer value {n} out of u32 range for '{field}'"),
        )
    })
}

pub(super) fn expect_u8(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<u8, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    u8::try_from(n).map_err(|_| {
        ManifestError::parse(
            line_no,
            format!("integer value {n} out of u8 range for '{field}'"),
        )
    })
}

pub(super) fn expect_usize(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<usize, ManifestError> {
    let n = expect_u64(value, field, line_no)?;
    usize::try_from(n).map_err(|_| {
        ManifestError::parse(
            line_no,
            format!("integer value {n} out of usize range for '{field}'"),
        )
    })
}

pub(super) fn expect_unique_non_empty_array(
    value: TomlValue,
    field: &str,
    line_no: usize,
) -> Result<Vec<String>, ManifestError> {
    match value {
        TomlValue::Array(items) => {
            let mut seen = BTreeSet::new();
            for item in &items {
                if item.trim().is_empty() {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("'{field}' cannot contain empty entries"),
                    ));
                }
                if !seen.insert(item.clone()) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate entry '{item}' in '{field}'"),
                    ));
                }
            }
            Ok(items)
        }
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected string array for '{field}'"),
        )),
    }
}
