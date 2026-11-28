//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::render_helpers::sha256_hex;
use super::{
    ParsedDesign, ParsedEvent, ParsedFunction, ParsedManifest, ParsedModule, ParsedProject,
};

// ---------------------------------------------------------------------------
// Deterministic Gift & Manifest Parser (Pure std)
// ---------------------------------------------------------------------------

pub(super) fn parse_project(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> ParsedProject {
    let clean_project = if project_name.trim().is_empty() {
        "GiftSystem".to_string()
    } else {
        project_name.trim().to_string()
    };

    let manifest = parse_manifest(&clean_project, gift_toml);

    let mut modules = Vec::new();
    let mut designs = Vec::new();
    let mut functions = Vec::new();
    let mut extern_adapters = BTreeSet::new();
    let mut all_secrets_present = false;

    for (path, src) in gift_files {
        let mod_name = extract_module_name(src).unwrap_or_else(|| {
            path.trim_end_matches(".gift")
                .rsplit('/')
                .next()
                .filter(|s| !s.is_empty())
                .unwrap_or("main")
                .to_string()
        });

        let mut imports = BTreeSet::new();
        let has_secret = src.contains("Secret<")
            || src.contains("secret ")
            || src.contains("SecretStr")
            || src.contains("Pii");
        if has_secret {
            all_secrets_present = true;
        }

        let mut active_design: Option<ParsedDesign> = None;
        let mut design_brace_depth: i32 = 0;

        for raw_line in src.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }

            if let Some(rest) = line.strip_prefix("use ") {
                let target = rest.trim_end_matches(';').trim();
                if !target.is_empty() {
                    imports.insert(target.to_string());
                }
            }

            if let Some(rest) = line
                .strip_prefix("extern ")
                .or_else(|| line.strip_prefix("host_adapter "))
            {
                let adapter = take_ident(rest);
                if !adapter.is_empty() {
                    extern_adapters.insert(adapter);
                }
            }

            if let Some(rest) = line.strip_prefix("design ") {
                if let Some(prev) = active_design.take() {
                    designs.push(prev);
                }
                let dname = take_ident(rest);
                let resolved_name = if dname.is_empty() {
                    "Controller".to_string()
                } else {
                    dname
                };
                active_design = Some(ParsedDesign {
                    name: resolved_name,
                    module_name: mod_name.clone(),
                    states: Vec::new(),
                    events: Vec::new(),
                    invariants: Vec::new(),
                });
                design_brace_depth = count_braces(line);
                if design_brace_depth <= 0
                    && line.contains('}')
                    && let Some(done) = active_design.take()
                {
                    designs.push(done);
                }
                continue;
            }

            if let Some(design) = active_design.as_mut() {
                if let Some(rest) = line.strip_prefix("state ") {
                    let (sname, stype) = parse_state_decl(rest);
                    if !sname.is_empty() {
                        design.states.push((sname, stype));
                    }
                } else if let Some(rest) = line.strip_prefix("transition ") {
                    let ev = parse_transition_decl(rest);
                    design.events.push(ev);
                } else if let Some(rest) = line.strip_prefix("on ") {
                    let ev = parse_on_decl(rest);
                    design.events.push(ev);
                } else if let Some(rest) = line.strip_prefix("guard ") {
                    let g = rest.trim_end_matches(';').trim().to_string();
                    if let Some(last_ev) = design.events.last_mut()
                        && last_ev.guard.is_none()
                        && !g.is_empty()
                    {
                        last_ev.guard = Some(g);
                    }
                } else if let Some(rest) = line
                    .strip_prefix("spec ")
                    .or_else(|| line.strip_prefix("invariant "))
                    .or_else(|| line.strip_prefix("requires "))
                    .or_else(|| line.strip_prefix("ensures "))
                {
                    let inv = rest.trim_end_matches(';').trim();
                    if !inv.is_empty() {
                        design.invariants.push(inv.to_string());
                    }
                }

                design_brace_depth += count_braces(line);
                if design_brace_depth <= 0
                    && let Some(done) = active_design.take()
                {
                    designs.push(done);
                }
                continue;
            }

            if let Some(rest) = line
                .strip_prefix("pub fn ")
                .or_else(|| line.strip_prefix("fn "))
            {
                let fname = take_ident(rest);
                if !fname.is_empty() {
                    let (zone, effects) = classify_function_zone(line);
                    if zone == "ZoneC" {
                        extern_adapters.insert(format!("{mod_name}::{fname}"));
                    }
                    functions.push(ParsedFunction {
                        name: fname,
                        module_name: mod_name.clone(),
                        zone,
                        effects,
                    });
                }
            }
        }

        if let Some(done) = active_design.take() {
            designs.push(done);
        }

        modules.push(ParsedModule {
            name: mod_name,
            path: path.clone(),
            sha256: sha256_hex(src.as_bytes()),
            imports,
            has_secret,
        });
    }

    ParsedProject {
        project_name: clean_project,
        manifest,
        modules,
        designs,
        functions,
        extern_adapters,
        all_secrets_present,
    }
}

fn parse_manifest(default_name: &str, gift_toml: Option<&str>) -> ParsedManifest {
    let mut package_name = default_name.to_string();
    let mut package_version = "0.1.0".to_string();
    let mut workspace_members = Vec::new();
    let mut dependencies = BTreeMap::new();

    if let Some(toml) = gift_toml {
        let mut section = String::new();
        for raw_line in toml.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            if let Some((lhs, rhs)) = line.split_once('=') {
                let key = lhs.trim();
                let val = rhs.trim();
                match section.as_str() {
                    "package" => {
                        if key == "name" {
                            let s = unquote(val);
                            if !s.is_empty() {
                                package_name = s;
                            }
                        } else if key == "version" {
                            let s = unquote(val);
                            if !s.is_empty() {
                                package_version = s;
                            }
                        }
                    }
                    "workspace" => {
                        if key == "members" {
                            let inner = val.trim_start_matches('[').trim_end_matches(']');
                            for item in inner.split(',') {
                                let m = unquote(item.trim());
                                if !m.is_empty() {
                                    workspace_members.push(m);
                                }
                            }
                        }
                    }
                    "dependencies" => {
                        let ver = if val.starts_with('{') {
                            extract_inline_version(val).unwrap_or_else(|| "0.1.0".to_string())
                        } else {
                            let s = unquote(val);
                            if s.is_empty() { "0.1.0".to_string() } else { s }
                        };
                        if !key.is_empty() {
                            dependencies.insert(key.to_string(), ver);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    workspace_members.sort();
    workspace_members.dedup();

    ParsedManifest {
        package_name,
        package_version,
        workspace_members,
        dependencies,
    }
}

fn extract_inline_version(table_str: &str) -> Option<String> {
    let inner = table_str.trim_start_matches('{').trim_end_matches('}');
    for pair in inner.split(',') {
        if let Some((k, v)) = pair.split_once('=')
            && k.trim() == "version"
        {
            let s = unquote(v.trim());
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

fn unquote(s: &str) -> String {
    let trimmed = s.trim();
    if ((trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
        && trimmed.len() >= 2
    {
        return trimmed[1..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
}

fn extract_module_name(src: &str) -> Option<String> {
    for raw_line in src.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("module ") {
            let name = rest
                .trim_end_matches(';')
                .trim_end_matches('{')
                .trim()
                .to_string();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    None
}

fn take_ident(s: &str) -> String {
    s.trim()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

fn count_braces(line: &str) -> i32 {
    let mut delta: i32 = 0;
    for ch in line.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

fn parse_state_decl(rest: &str) -> (String, String) {
    let cleaned = rest.trim_end_matches(';').trim_end_matches('{').trim();
    if let Some((left, right)) = cleaned.split_once(':') {
        let name = take_ident(left);
        let ty = right.split('=').next().unwrap_or("i64").trim().to_string();
        (name, if ty.is_empty() { "i64".to_string() } else { ty })
    } else {
        let name = take_ident(cleaned);
        (name, "bool".to_string())
    }
}

fn parse_transition_decl(rest: &str) -> ParsedEvent {
    // Supports forms like: `Idle -> Active on Start when pressure >= 10`
    let cleaned = rest.trim_end_matches(';').trim_end_matches('{').trim();
    let (lhs, rhs) = cleaned.split_once("->").unwrap_or((cleaned, ""));
    let from_state = {
        let id = take_ident(lhs);
        if id.is_empty() { None } else { Some(id) }
    };
    let to_state = {
        let id = take_ident(rhs);
        if id.is_empty() { None } else { Some(id) }
    };
    let name = if let Some((_, after_on)) = rhs.split_once(" on ") {
        let id = take_ident(after_on);
        if id.is_empty() {
            "StepTransition".to_string()
        } else {
            id
        }
    } else {
        match (&from_state, &to_state) {
            (Some(f), Some(t)) => format!("{f}_to_{t}"),
            _ => "StepTransition".to_string(),
        }
    };
    let guard = extract_guard_clause(rhs);
    ParsedEvent {
        name,
        from_state,
        to_state,
        guard,
    }
}

fn parse_on_decl(rest: &str) -> ParsedEvent {
    let cleaned = rest.trim_end_matches(';').trim_end_matches('{').trim();
    let name = {
        let id = take_ident(cleaned);
        if id.is_empty() {
            "Event".to_string()
        } else {
            id
        }
    };
    let guard = extract_guard_clause(cleaned);
    let to_state = cleaned
        .split_once("->")
        .map(|(_, after)| take_ident(after))
        .filter(|s| !s.is_empty());

    ParsedEvent {
        name,
        from_state: None,
        to_state,
        guard,
    }
}

fn extract_guard_clause(s: &str) -> Option<String> {
    let raw = if let Some((_, after)) = s.split_once(" when ") {
        after
    } else if let Some((_, after)) = s.split_once(" if ") {
        after
    } else {
        return None;
    };
    let trimmed = raw
        .split("->")
        .next()
        .unwrap_or(raw)
        .split('{')
        .next()
        .unwrap_or(raw)
        .trim_end_matches(';')
        .trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn classify_function_zone(line: &str) -> (&'static str, Vec<String>) {
    let mut effects = Vec::new();
    if let Some((_, after_with)) = line.split_once(" with ") {
        let eff_slice = after_with
            .split("->")
            .next()
            .unwrap_or(after_with)
            .split('{')
            .next()
            .unwrap_or(after_with);
        for tok in eff_slice.split(|c: char| c == ',' || c == '+' || c.is_whitespace()) {
            let clean = tok.trim();
            if !clean.is_empty() {
                effects.push(clean.to_string());
            }
        }
    }
    if line.contains("extern") || line.contains("HostAdapter") || line.contains("ffi") {
        ("ZoneC", effects)
    } else if !effects.is_empty()
        || line.contains("IO")
        || line.contains("Db")
        || line.contains("Net")
        || line.contains("Clock")
    {
        ("ZoneB", effects)
    } else {
        ("ZoneA", effects)
    }
}

