// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Gift v1.0 multi-file workspace manifest (`gift.toml`), dependency DAG resolution,
//! and offline lockfile (`gift.lock`) verification.
//!
//! Pure `std` implementation with deterministic `BTreeMap`/`BTreeSet` ordering and
//! FIPS 180-4 SHA-256 content digests.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code for malformed `gift.toml` or `gift.lock` syntax and schema violations.
pub const ERR_PKG_PARSE: &str = "E-PKG-PARSE";
/// Error code for cyclic package dependencies in a workspace DAG.
pub const ERR_PKG_CYCLE: &str = "E-PKG-CYCLE";
/// Error code for missing workspace members or unresolved local path dependencies.
pub const ERR_PKG_MISSING_MEMBER: &str = "E-PKG-MISSING-MEMBER";
/// Error code for lockfile digest, file-set, or root-hash drift.
pub const ERR_PKG_LOCK_DRIFT: &str = "E-PKG-LOCK-DRIFT";

/// Structured diagnostic error for manifest parsing, DAG resolution, and lockfile checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestError {
    pub code: &'static str,
    pub line: Option<usize>,
    pub message: String,
}

impl ManifestError {
    pub fn parse(line: usize, message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: Some(line),
            message: message.into(),
        }
    }

    pub fn parse_global(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_PARSE,
            line: None,
            message: message.into(),
        }
    }

    pub fn cycle(cycle_nodes: &[String]) -> Self {
        Self {
            code: ERR_PKG_CYCLE,
            line: None,
            message: format!("cyclic dependency detected: {}", cycle_nodes.join(" -> ")),
        }
    }

    pub fn missing_member(member: impl AsRef<str>, detail: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_MISSING_MEMBER,
            line: None,
            message: format!(
                "missing workspace member '{}': {}",
                member.as_ref(),
                detail.into()
            ),
        }
    }

    pub fn lock_drift(message: impl Into<String>) -> Self {
        Self {
            code: ERR_PKG_LOCK_DRIFT,
            line: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "[{}] line {}: {}", self.code, line, self.message),
            None => write!(f, "[{}] {}", self.code, self.message),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Package metadata from the `[package]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageMeta {
    pub name: String,
    pub version: String,
    pub edition: String,
    pub entry: Option<String>,
    pub description: Option<String>,
}

/// Workspace configuration from the `[workspace]` section of `gift.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceConfig {
    pub members: Vec<String>,
    pub exclude: Vec<String>,
    pub resolver: Option<String>,
}

/// Single dependency specification from `[dependencies]` or `[dependencies.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependencySpec {
    pub name: String,
    pub version: Option<String>,
    pub path: Option<String>,
    pub optional: bool,
    pub features: Vec<String>,
}

/// Parsed representation of a Gift v1.0 `gift.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GiftManifest {
    pub package: Option<PackageMeta>,
    pub workspace: Option<WorkspaceConfig>,
    pub dependencies: BTreeMap<String, DependencySpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ActiveSection {
    None,
    Package,
    Workspace,
    Dependencies,
    DependencyTable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TomlValue {
    Str(String),
    Bool(bool),
    Array(Vec<String>),
    InlineTable(BTreeMap<String, TomlValue>),
}

/// Parses a Gift v1.0 `gift.toml` manifest supporting `[package]`, `[workspace]`,
/// `[dependencies]`, and `[dependencies.<name>]` sections.
pub fn parse_gift_toml(input: &str) -> Result<GiftManifest, ManifestError> {
    let lines: Vec<&str> = input.lines().collect();
    let mut section = ActiveSection::None;

    let mut seen_package_section = false;
    let mut seen_workspace_section = false;
    let mut seen_dependencies_section = false;
    let mut seen_dep_subtables: BTreeSet<String> = BTreeSet::new();

    let mut pkg_name: Option<String> = None;
    let mut pkg_version: Option<String> = None;
    let mut pkg_edition: Option<String> = None;
    let mut pkg_entry: Option<String> = None;
    let mut pkg_description: Option<String> = None;

    let mut ws_members: Option<Vec<String>> = None;
    let mut ws_exclude: Option<Vec<String>> = None;
    let mut ws_resolver: Option<String> = None;

    let mut dependencies: BTreeMap<String, DependencySpec> = BTreeMap::new();
    let mut dep_subtable_fields: BTreeMap<String, (usize, BTreeMap<String, TomlValue>)> =
        BTreeMap::new();

    let mut idx = 0usize;
    while idx < lines.len() {
        let line_no = idx + 1;
        let stripped = strip_toml_comment(lines[idx]).trim();
        idx += 1;

        if stripped.is_empty() {
            continue;
        }

        if stripped.starts_with('[') {
            if !stripped.ends_with(']') || stripped.starts_with("[[") {
                return Err(ManifestError::parse(
                    line_no,
                    format!("invalid section header '{stripped}'"),
                ));
            }
            let header = stripped[1..stripped.len() - 1].trim();
            if header.is_empty() {
                return Err(ManifestError::parse(line_no, "empty section header"));
            }

            if header == "package" {
                if seen_package_section {
                    return Err(ManifestError::parse(line_no, "duplicate [package] section"));
                }
                seen_package_section = true;
                section = ActiveSection::Package;
            } else if header == "workspace" {
                if seen_workspace_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [workspace] section",
                    ));
                }
                seen_workspace_section = true;
                section = ActiveSection::Workspace;
            } else if header == "dependencies" {
                if seen_dependencies_section {
                    return Err(ManifestError::parse(
                        line_no,
                        "duplicate [dependencies] section",
                    ));
                }
                seen_dependencies_section = true;
                section = ActiveSection::Dependencies;
            } else if let Some(dep_name_raw) = header.strip_prefix("dependencies.") {
                let dep_name = parse_key_name(dep_name_raw.trim(), line_no)?;
                if !seen_dep_subtables.insert(dep_name.clone())
                    || dependencies.contains_key(&dep_name)
                {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{dep_name}'"),
                    ));
                }
                dep_subtable_fields.insert(dep_name.clone(), (line_no, BTreeMap::new()));
                section = ActiveSection::DependencyTable(dep_name);
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unsupported section '[{header}]'"),
                ));
            }
            continue;
        }

        if section == ActiveSection::None {
            return Err(ManifestError::parse(
                line_no,
                "key-value pair found before any section header",
            ));
        }

        let (raw_key, raw_val_head) = split_key_value(stripped, line_no)?;
        let key = parse_key_name(raw_key, line_no)?;

        // Support multi-line arrays and inline tables.
        let mut raw_val = raw_val_head.to_string();
        while has_unclosed_delimiters(&raw_val) {
            if idx >= lines.len() {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unterminated array or inline table for key '{key}'"),
                ));
            }
            let next_part = strip_toml_comment(lines[idx]).trim();
            idx += 1;
            if !next_part.is_empty() {
                raw_val.push(' ');
                raw_val.push_str(next_part);
            }
        }

        let value = parse_toml_value(raw_val.trim(), line_no)?;

        match &section {
            ActiveSection::None => {
                return Err(ManifestError::parse(
                    line_no,
                    "key-value pair found before any section header",
                ));
            }
            ActiveSection::Package => match key.as_str() {
                "name" => {
                    if pkg_name.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.name"));
                    }
                    let s = expect_non_empty_string(value, "package.name", line_no)?;
                    pkg_name = Some(s);
                }
                "version" => {
                    if pkg_version.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.version"));
                    }
                    let s = expect_non_empty_string(value, "package.version", line_no)?;
                    pkg_version = Some(s);
                }
                "license" | "authors" => {
                    let _ = expect_non_empty_string(value, "package.meta", line_no)?;
                }
                "edition" => {
                    if pkg_edition.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.edition"));
                    }
                    let s = expect_non_empty_string(value, "package.edition", line_no)?;
                    pkg_edition = Some(s);
                }
                "entry" => {
                    if pkg_entry.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate package.entry"));
                    }
                    let s = expect_non_empty_string(value, "package.entry", line_no)?;
                    pkg_entry = Some(s);
                }
                "description" => {
                    if pkg_description.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate package.description",
                        ));
                    }
                    let s = expect_string(value, "package.description", line_no)?;
                    pkg_description = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [package]"),
                    ));
                }
            },
            ActiveSection::Workspace => match key.as_str() {
                "members" => {
                    if ws_members.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.members"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.members", line_no)?;
                    ws_members = Some(arr);
                }
                "exclude" => {
                    if ws_exclude.is_some() {
                        return Err(ManifestError::parse(line_no, "duplicate workspace.exclude"));
                    }
                    let arr = expect_unique_non_empty_array(value, "workspace.exclude", line_no)?;
                    ws_exclude = Some(arr);
                }
                "resolver" => {
                    if ws_resolver.is_some() {
                        return Err(ManifestError::parse(
                            line_no,
                            "duplicate workspace.resolver",
                        ));
                    }
                    let s = expect_non_empty_string(value, "workspace.resolver", line_no)?;
                    ws_resolver = Some(s);
                }
                other => {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("unknown key '{other}' in [workspace]"),
                    ));
                }
            },
            ActiveSection::Dependencies => {
                if dependencies.contains_key(&key) || dep_subtable_fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate dependency '{key}'"),
                    ));
                }
                let spec = build_dependency_spec(&key, value, line_no)?;
                dependencies.insert(key, spec);
            }
            ActiveSection::DependencyTable(dep_name) => {
                let (_, fields) = dep_subtable_fields
                    .get_mut(dep_name)
                    .ok_or_else(|| ManifestError::parse(line_no, "internal subtable error"))?;
                if fields.contains_key(&key) {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate key '{key}' in [dependencies.{dep_name}]"),
                    ));
                }
                fields.insert(key, value);
            }
        }
    }

    for (dep_name, (sub_line, fields)) in dep_subtable_fields {
        let spec = build_dependency_spec(&dep_name, TomlValue::InlineTable(fields), sub_line)?;
        dependencies.insert(dep_name, spec);
    }

    let package = if seen_package_section {
        let name = pkg_name.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'name'")
        })?;
        let version = pkg_version.ok_or_else(|| {
            ManifestError::parse_global("[package] section is missing required field 'version'")
        })?;
        Some(PackageMeta {
            name,
            version,
            edition: pkg_edition.unwrap_or_else(|| "1.0".to_string()),
            entry: pkg_entry,
            description: pkg_description,
        })
    } else {
        None
    };

    let workspace = if seen_workspace_section {
        Some(WorkspaceConfig {
            members: ws_members.unwrap_or_default(),
            exclude: ws_exclude.unwrap_or_default(),
            resolver: ws_resolver,
        })
    } else {
        None
    };

    if package.is_none() && workspace.is_none() {
        return Err(ManifestError::parse_global(
            "manifest must declare at least a [package] or [workspace] section",
        ));
    }

    Ok(GiftManifest {
        package,
        workspace,
        dependencies,
    })
}

fn build_dependency_spec(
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

fn strip_toml_comment(line: &str) -> &str {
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

fn split_key_value(line: &str, line_no: usize) -> Result<(&str, &str), ManifestError> {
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

fn parse_key_name(raw: &str, line_no: usize) -> Result<String, ManifestError> {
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

fn has_unclosed_delimiters(raw: &str) -> bool {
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

fn parse_toml_value(raw: &str, line_no: usize) -> Result<TomlValue, ManifestError> {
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

    Err(ManifestError::parse(
        line_no,
        format!("unsupported value syntax '{raw}'"),
    ))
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

fn parse_string_literal(raw: &str, line_no: usize) -> Result<String, ManifestError> {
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

fn expect_string(value: TomlValue, field: &str, line_no: usize) -> Result<String, ManifestError> {
    match value {
        TomlValue::Str(s) => Ok(s),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected string for '{field}'"),
        )),
    }
}

fn expect_non_empty_string(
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

fn expect_bool(value: TomlValue, field: &str, line_no: usize) -> Result<bool, ManifestError> {
    match value {
        TomlValue::Bool(b) => Ok(b),
        _ => Err(ManifestError::parse(
            line_no,
            format!("expected boolean for '{field}'"),
        )),
    }
}

fn expect_unique_non_empty_array(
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

/// Multi-package workspace dependency DAG with deterministic Kahn topological sorting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceGraph {
    packages: BTreeMap<String, GiftManifest>,
    workspace_members: BTreeSet<String>,
}

impl WorkspaceGraph {
    /// Creates an empty workspace dependency graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a single package manifest into the graph.
    pub fn add_package(&mut self, manifest: GiftManifest) -> Result<(), ManifestError> {
        let pkg_name = manifest
            .package
            .as_ref()
            .map(|p| p.name.clone())
            .ok_or_else(|| {
                ManifestError::parse_global(
                    "cannot add virtual manifest without [package] to WorkspaceGraph",
                )
            })?;

        if self.packages.contains_key(&pkg_name) {
            return Err(ManifestError::parse_global(format!(
                "duplicate package '{pkg_name}' in workspace graph"
            )));
        }

        self.packages.insert(pkg_name, manifest);
        Ok(())
    }

    /// Builds a `WorkspaceGraph` from an optional root manifest and a map of
    /// `member_path -> GiftManifest`.
    ///
    /// Verifies that every active member listed in `[workspace].members` exists in
    /// `member_manifests`, returning `E-PKG-MISSING-MEMBER` if any member is absent.
    pub fn from_manifests(
        root: Option<&GiftManifest>,
        member_manifests: &BTreeMap<String, GiftManifest>,
    ) -> Result<Self, ManifestError> {
        let mut graph = Self::new();

        if let Some(root_manifest) = root {
            if let Some(ws) = &root_manifest.workspace {
                let excluded: BTreeSet<&str> = ws.exclude.iter().map(String::as_str).collect();
                for member_path in &ws.members {
                    if excluded.contains(member_path.as_str()) {
                        continue;
                    }
                    let member_manifest = member_manifests.get(member_path).ok_or_else(|| {
                        ManifestError::missing_member(
                            member_path,
                            "declared in [workspace].members but manifest was not provided",
                        )
                    })?;
                    graph.workspace_members.insert(member_path.clone());
                    graph.add_package(member_manifest.clone())?;
                }
            }
            if root_manifest.package.is_some() {
                graph.add_package(root_manifest.clone())?;
            }
        } else {
            for (member_path, manifest) in member_manifests {
                graph.workspace_members.insert(member_path.clone());
                graph.add_package(manifest.clone())?;
            }
        }

        graph.validate_local_dependencies()?;
        Ok(graph)
    }

    /// Convenience loader that parses raw TOML strings for the optional root manifest
    /// and member manifests, then constructs the `WorkspaceGraph`.
    pub fn from_toml_sources(
        root_toml: Option<&str>,
        member_tomls: &BTreeMap<String, String>,
    ) -> Result<Self, ManifestError> {
        let root_manifest = match root_toml {
            Some(src) => Some(parse_gift_toml(src)?),
            None => None,
        };

        let mut parsed_members = BTreeMap::new();
        for (member_path, src) in member_tomls {
            let manifest = parse_gift_toml(src)?;
            parsed_members.insert(member_path.clone(), manifest);
        }

        Self::from_manifests(root_manifest.as_ref(), &parsed_members)
    }

    /// Returns the registered package manifests in deterministic lexicographical order.
    pub fn packages(&self) -> &BTreeMap<String, GiftManifest> {
        &self.packages
    }

    /// Returns the active workspace member paths loaded into the graph.
    pub fn workspace_members(&self) -> &BTreeSet<String> {
        &self.workspace_members
    }

    /// Ensures every local `path` dependency resolves to a package present in the graph.
    pub fn validate_local_dependencies(&self) -> Result<(), ManifestError> {
        for (pkg_name, manifest) in &self.packages {
            for (dep_name, spec) in &manifest.dependencies {
                if spec.path.is_some() && !self.packages.contains_key(dep_name) {
                    return Err(ManifestError::missing_member(
                        dep_name,
                        format!(
                            "referenced as path dependency by package '{pkg_name}' (path = '{}')",
                            spec.path.as_deref().unwrap_or("")
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Runs Kahn's topological sort over workspace packages with deterministic
    /// lexicographical tie-breaking.
    ///
    /// Dependencies appear before their dependents in the returned build order.
    /// Returns `E-PKG-MISSING-MEMBER` if a local path dependency is unresolved, or
    /// `E-PKG-CYCLE` if any cycle exists in the dependency DAG.
    pub fn resolve_build_order(&self) -> Result<Vec<String>, ManifestError> {
        self.validate_local_dependencies()?;

        // `in_degree[pkg]` = number of workspace packages that `pkg` depends on.
        // `dependents[dep]` = workspace packages that depend on `dep`.
        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut workspace_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for pkg_name in self.packages.keys() {
            in_degree.insert(pkg_name.clone(), 0);
            dependents.insert(pkg_name.clone(), BTreeSet::new());
            workspace_deps.insert(pkg_name.clone(), BTreeSet::new());
        }

        for (pkg_name, manifest) in &self.packages {
            for dep_name in manifest.dependencies.keys() {
                if self.packages.contains_key(dep_name)
                    && let Some(deps) = workspace_deps.get_mut(pkg_name)
                    && deps.insert(dep_name.clone())
                {
                    if let Some(deg) = in_degree.get_mut(pkg_name) {
                        *deg += 1;
                    }
                    if let Some(rev) = dependents.get_mut(dep_name) {
                        rev.insert(pkg_name.clone());
                    }
                }
            }
        }

        let mut ready: BTreeSet<String> = BTreeSet::new();
        for (pkg_name, &deg) in &in_degree {
            if deg == 0 {
                ready.insert(pkg_name.clone());
            }
        }

        let mut build_order = Vec::with_capacity(self.packages.len());
        while let Some(current) = ready.pop_first() {
            build_order.push(current.clone());
            if let Some(rev_nodes) = dependents.get(&current) {
                for dependent in rev_nodes {
                    if let Some(deg) = in_degree.get_mut(dependent) {
                        *deg -= 1;
                        if *deg == 0 {
                            ready.insert(dependent.clone());
                        }
                    }
                }
            }
        }

        if build_order.len() != self.packages.len() {
            let remaining: BTreeSet<String> = in_degree
                .into_iter()
                .filter_map(|(name, deg)| if deg > 0 { Some(name) } else { None })
                .collect();
            let cycle = extract_deterministic_cycle(&remaining, &workspace_deps);
            return Err(ManifestError::cycle(&cycle));
        }

        Ok(build_order)
    }
}

fn extract_deterministic_cycle(
    remaining: &BTreeSet<String>,
    workspace_deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let Some(mut current) = remaining.iter().next().cloned() else {
        return Vec::new();
    };
    let mut visited_at: BTreeMap<String, usize> = BTreeMap::new();
    let mut path: Vec<String> = Vec::new();

    loop {
        if let Some(&start_idx) = visited_at.get(&current) {
            let mut cycle = path[start_idx..].to_vec();
            cycle.push(current);
            return cycle;
        }
        visited_at.insert(current.clone(), path.len());
        path.push(current.clone());

        if let Some(next) = workspace_deps
            .get(&current)
            .and_then(|deps| deps.iter().find(|d| remaining.contains(*d)))
        {
            current = next.clone();
        } else {
            return remaining.iter().cloned().collect();
        }
    }
}

/// Offline lockfile (`gift.lock`) pinning deterministic SHA-256 content digests
/// for every file in a Gift workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftLockfile {
    pub format_version: u32,
    pub entries: BTreeMap<String, String>,
    pub root_digest: String,
}

impl GiftLockfile {
    /// Generates a deterministic `GiftLockfile` for the given `path -> content` map.
    pub fn generate_lockfile(files: &BTreeMap<String, String>) -> Self {
        generate_lockfile(files)
    }

    /// Verifies that `files` matches this lockfile with zero drift.
    ///
    /// Returns `E-PKG-LOCK-DRIFT` on any missing file, extra file, content digest
    /// mismatch, or tampered `root_digest`.
    pub fn verify_lockfile(&self, files: &BTreeMap<String, String>) -> Result<(), ManifestError> {
        if self.format_version != 1 {
            return Err(ManifestError::lock_drift(format!(
                "unsupported gift.lock format version {}",
                self.format_version
            )));
        }

        for expected_path in self.entries.keys() {
            if !files.contains_key(expected_path) {
                return Err(ManifestError::lock_drift(format!(
                    "locked file '{expected_path}' is missing from workspace"
                )));
            }
        }

        for actual_path in files.keys() {
            if !self.entries.contains_key(actual_path) {
                return Err(ManifestError::lock_drift(format!(
                    "unexpected unlocked file '{actual_path}' found in workspace"
                )));
            }
        }

        for (path, content) in files {
            let expected_digest = self.entries.get(path).ok_or_else(|| {
                ManifestError::lock_drift(format!("missing lock entry for '{path}'"))
            })?;
            let actual_digest = compute_deterministic_digest(content.as_bytes());
            if &actual_digest != expected_digest {
                return Err(ManifestError::lock_drift(format!(
                    "content digest drift for '{path}': expected {expected_digest}, got {actual_digest}"
                )));
            }
        }

        let expected_root = compute_root_digest(&self.entries);
        if self.root_digest != expected_root {
            return Err(ManifestError::lock_drift(format!(
                "lockfile root digest drift: expected {expected_root}, got {}",
                self.root_digest
            )));
        }

        Ok(())
    }

    /// Serializes the lockfile into a deterministic canonical `gift.lock` text format.
    pub fn to_lock_string(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("version = {}\n", self.format_version));
        out.push_str(&format!("root_digest = \"{}\"\n", self.root_digest));
        for (path, digest) in &self.entries {
            out.push_str(&format!("file \"{path}\" = \"{digest}\"\n"));
        }
        out
    }

    /// Parses a canonical `gift.lock` text representation back into a `GiftLockfile`.
    pub fn parse_lock_string(input: &str) -> Result<Self, ManifestError> {
        let mut format_version: Option<u32> = None;
        let mut root_digest: Option<String> = None;
        let mut entries: BTreeMap<String, String> = BTreeMap::new();

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("version") {
                let tmp_ver = format!("version{rest}");
                let (_, val) = split_key_value(&tmp_ver, line_no)?;
                let parsed = val.parse::<u32>().map_err(|_| {
                    ManifestError::parse(line_no, format!("invalid lockfile version '{val}'"))
                })?;
                format_version = Some(parsed);
            } else if let Some(rest) = line.strip_prefix("root_digest") {
                let tmp_dig = format!("root_digest{rest}");
                let (_, val) = split_key_value(&tmp_dig, line_no)?;
                root_digest = Some(parse_string_literal(val, line_no)?);
            } else if let Some(rest) = line.strip_prefix("file ") {
                let (path_raw, digest_raw) = split_key_value(rest.trim(), line_no)?;
                let path = parse_string_literal(path_raw, line_no)?;
                let digest = parse_string_literal(digest_raw, line_no)?;
                if entries.insert(path.clone(), digest).is_some() {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate lockfile entry for '{path}'"),
                    ));
                }
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unexpected gift.lock directive '{line}'"),
                ));
            }
        }

        Ok(Self {
            format_version: format_version.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'version' field")
            })?,
            entries,
            root_digest: root_digest.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'root_digest' field")
            })?,
        })
    }
}

/// Generates a deterministic `GiftLockfile` over a sorted `BTreeMap<path, content>`.
pub fn generate_lockfile(files: &BTreeMap<String, String>) -> GiftLockfile {
    let mut entries = BTreeMap::new();
    for (path, content) in files {
        let digest = compute_deterministic_digest(content.as_bytes());
        entries.insert(path.clone(), digest);
    }
    let root_digest = compute_root_digest(&entries);
    GiftLockfile {
        format_version: 1,
        entries,
        root_digest,
    }
}

fn compute_root_digest(entries: &BTreeMap<String, String>) -> String {
    let mut canonical = Vec::new();
    for (path, digest) in entries {
        canonical.extend_from_slice(path.as_bytes());
        canonical.push(0x00);
        canonical.extend_from_slice(digest.as_bytes());
        canonical.push(b'\n');
    }
    compute_deterministic_digest(&canonical)
}

/// Computes a deterministic 256-bit SHA-256 content digest via `sha2` formatted as `sha256:<64 hex chars>`.
pub fn compute_deterministic_digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(bytes);
    format!(
        "sha256:{}",
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_gift_toml_manifest() {
        let toml = r#"
# Root workspace + package manifest
[package]
name = "vault-app"
version = "1.0.0"
edition = "1.0"
entry = "src/main.gift"
description = "Flagship Gift v1.0 vault"

[workspace]
members = [
    "crates/ledger",
    "crates/crypto",
]
exclude = ["crates/scratch"]
resolver = "v1"

[dependencies]
ledger = { path = "crates/ledger", version = "1.0.0", features = ["strict", "audit"] }
std-math = "1.0.0"

[dependencies.crypto]
path = "crates/crypto"
optional = true
"#;

        let manifest = parse_gift_toml(toml).expect("valid gift.toml should parse");
        let pkg = manifest.package.expect("package section should exist");
        assert_eq!(pkg.name, "vault-app");
        assert_eq!(pkg.version, "1.0.0");
        assert_eq!(pkg.edition, "1.0");
        assert_eq!(pkg.entry.as_deref(), Some("src/main.gift"));
        assert_eq!(pkg.description.as_deref(), Some("Flagship Gift v1.0 vault"));

        let ws = manifest.workspace.expect("workspace section should exist");
        assert_eq!(ws.members, vec!["crates/ledger", "crates/crypto"]);
        assert_eq!(ws.exclude, vec!["crates/scratch"]);
        assert_eq!(ws.resolver.as_deref(), Some("v1"));

        assert_eq!(manifest.dependencies.len(), 3);
        let ledger = &manifest.dependencies["ledger"];
        assert_eq!(ledger.path.as_deref(), Some("crates/ledger"));
        assert_eq!(ledger.version.as_deref(), Some("1.0.0"));
        assert_eq!(ledger.features, vec!["strict", "audit"]);
        assert!(!ledger.optional);

        let std_math = &manifest.dependencies["std-math"];
        assert_eq!(std_math.version.as_deref(), Some("1.0.0"));
        assert_eq!(std_math.path, None);

        let crypto = &manifest.dependencies["crypto"];
        assert_eq!(crypto.path.as_deref(), Some("crates/crypto"));
        assert!(crypto.optional);
    }

    #[test]
    fn rejects_malformed_gift_toml_with_parse_error() {
        let missing_version = r#"
[package]
name = "broken"
"#;
        let err = parse_gift_toml(missing_version).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);

        let unknown_section = r#"
[unknown]
foo = "bar"
"#;
        let err = parse_gift_toml(unknown_section).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);
        assert_eq!(err.line, Some(2));

        let empty_dep_table = r#"
[package]
name = "app"
version = "0.1.0"

[dependencies]
bad = { optional = true }
"#;
        let err = parse_gift_toml(empty_dep_table).unwrap_err();
        assert_eq!(err.code, ERR_PKG_PARSE);
    }

    #[test]
    fn resolves_topological_build_order_with_lexicographical_tie_breaking() {
        let root_toml = r#"
[workspace]
members = ["pkg/app", "pkg/zeta", "pkg/alpha", "pkg/base"]
"#;
        let mut members = BTreeMap::new();
        members.insert(
            "pkg/base".to_string(),
            r#"
[package]
name = "base"
version = "1.0.0"
"#
            .to_string(),
        );
        members.insert(
            "pkg/zeta".to_string(),
            r#"
[package]
name = "zeta"
version = "1.0.0"

[dependencies]
base = { path = "../base" }
"#
            .to_string(),
        );
        members.insert(
            "pkg/alpha".to_string(),
            r#"
[package]
name = "alpha"
version = "1.0.0"

[dependencies]
base = { path = "../base" }
"#
            .to_string(),
        );
        members.insert(
            "pkg/app".to_string(),
            r#"
[package]
name = "app"
version = "1.0.0"

[dependencies]
zeta = { path = "../zeta" }
alpha = { path = "../alpha" }
"#
            .to_string(),
        );

        let graph = WorkspaceGraph::from_toml_sources(Some(root_toml), &members)
            .expect("valid workspace DAG should load");
        let order = graph
            .resolve_build_order()
            .expect("acyclic DAG should resolve");

        // `base` first, then `alpha` before `zeta` (lexicographical tie-break), then `app`.
        assert_eq!(order, vec!["base", "alpha", "zeta", "app"]);
    }

    #[test]
    fn detects_missing_workspace_member_and_missing_path_dep() {
        let root_toml = r#"
[workspace]
members = ["pkg/present", "pkg/absent"]
"#;
        let mut members = BTreeMap::new();
        members.insert(
            "pkg/present".to_string(),
            "[package]\nname = \"present\"\nversion = \"1.0.0\"\n".to_string(),
        );

        let err = WorkspaceGraph::from_toml_sources(Some(root_toml), &members).unwrap_err();
        assert_eq!(err.code, ERR_PKG_MISSING_MEMBER);

        let mut graph = WorkspaceGraph::new();
        let dangling = parse_gift_toml(
            r#"
[package]
name = "consumer"
version = "1.0.0"

[dependencies]
ghost = { path = "../ghost" }
"#,
        )
        .unwrap();
        graph.add_package(dangling).unwrap();
        let err = graph.resolve_build_order().unwrap_err();
        assert_eq!(err.code, ERR_PKG_MISSING_MEMBER);
    }

    #[test]
    fn rejects_cyclic_dependencies_with_cycle_error() {
        let mut graph = WorkspaceGraph::new();
        let pkg_a = parse_gift_toml(
            r#"
[package]
name = "a"
version = "1.0.0"

[dependencies]
b = { path = "../b" }
"#,
        )
        .unwrap();
        let pkg_b = parse_gift_toml(
            r#"
[package]
name = "b"
version = "1.0.0"

[dependencies]
c = { path = "../c" }
"#,
        )
        .unwrap();
        let pkg_c = parse_gift_toml(
            r#"
[package]
name = "c"
version = "1.0.0"

[dependencies]
a = { path = "../a" }
"#,
        )
        .unwrap();

        graph.add_package(pkg_a).unwrap();
        graph.add_package(pkg_b).unwrap();
        graph.add_package(pkg_c).unwrap();

        let err = graph.resolve_build_order().unwrap_err();
        assert_eq!(err.code, ERR_PKG_CYCLE);
        assert!(err.message.contains("a -> b -> c -> a"));
    }

    #[test]
    fn computes_standard_sha256_digests_and_detects_lockfile_drift() {
        // FIPS 180-4 SHA-256 test vectors.
        assert_eq!(
            compute_deterministic_digest(b""),
            "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            compute_deterministic_digest(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let mut files = BTreeMap::new();
        files.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"vault\"\nversion = \"1.0.0\"\n".to_string(),
        );
        files.insert(
            "src/main.gift".to_string(),
            "module main\nfn main() -> Int { 42 }\n".to_string(),
        );

        let lock = generate_lockfile(&files);
        assert!(lock.verify_lockfile(&files).is_ok());

        // Round-trip lockfile text serialization.
        let serialized = lock.to_lock_string();
        let parsed_lock = GiftLockfile::parse_lock_string(&serialized).unwrap();
        assert_eq!(parsed_lock, lock);
        assert!(parsed_lock.verify_lockfile(&files).is_ok());

        // Content mutation triggers E-PKG-LOCK-DRIFT.
        let mut modified = files.clone();
        modified.insert(
            "src/main.gift".to_string(),
            "module main\nfn main() -> Int { 99 }\n".to_string(),
        );
        let err = lock.verify_lockfile(&modified).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Missing file triggers E-PKG-LOCK-DRIFT.
        let mut missing = files.clone();
        missing.remove("src/main.gift");
        let err = lock.verify_lockfile(&missing).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Extra unlocked file triggers E-PKG-LOCK-DRIFT.
        let mut extra = files.clone();
        extra.insert(
            "src/untracked.gift".to_string(),
            "module rogue\n".to_string(),
        );
        let err = lock.verify_lockfile(&extra).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);

        // Tampered root digest triggers E-PKG-LOCK-DRIFT.
        let mut tampered = lock.clone();
        tampered.root_digest =
            "sha256:0000000000000000000000000000000000000000000000000000000000000000".to_string();
        let err = tampered.verify_lockfile(&files).unwrap_err();
        assert_eq!(err.code, ERR_PKG_LOCK_DRIFT);
    }
}
