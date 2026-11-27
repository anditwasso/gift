// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `diagrams_arch_c4`: Standalone, deterministic Architecture & Structural Engineering
//! Diagram synthesizer for Pure Unified Gift v1.0 source maps.
//!
//! Produces 4 world-standard architectural views from a deterministic map of
//! `(relative_path -> gift_source)` and an optional `gift.toml` manifest:
//! 1. **C4 Context & Container Architecture Diagram** (Structurizr DSL + PlantUML + Mermaid + DOT)
//! 2. **Module & Package Dependency DAG** (grouped by `workspace` / `local` / `stdlib`)
//! 3. **Zone A/B/C Deployment & Security Boundary Topology** (`core_m0` Pure / `dist_m2` Effectful / `Zone C` HostAdapter)
//! 4. **Domain Type & Record/Enum Class Hierarchy Diagram** (Mermaid `classDiagram` + PlantUML + DOT)
//!
//! Pure `std` only (`BTreeMap`/`BTreeSet`), zero `unsafe`, zero `HashMap`/`HashSet`,
//! and 100% deterministic output across invocations.

use std::collections::{BTreeMap, BTreeSet};

/// A single synthesized Architecture & Structural Engineering diagram artifact.
///
/// Tuple conventions:
/// - `nodes`: `(id, label, kind, group)`
/// - `edges`: `(from_id, to_id, label, is_dashed)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchDiagramArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    pub nodes: Vec<(String, String, String, String)>,
    pub edges: Vec<(String, String, String, bool)>,
    pub mermaid: String,
    pub dot: String,
    pub plantuml: String,
    pub structurizr_dsl: Option<String>,
}

/// Generate all 4 deterministic Architecture & Structural Engineering diagrams from
/// a sorted map of Gift source files (`relative_path -> source_text`) and an optional
/// `gift.toml` workspace/package manifest.
pub fn generate_arch_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> Vec<ArchDiagramArtifact> {
    let manifest = gift_toml.map(parse_gift_manifest).unwrap_or_default();
    let effective_project = if !project_name.trim().is_empty() {
        project_name.trim().to_string()
    } else if let Some(pkg) = &manifest.package_name {
        pkg.clone()
    } else {
        "gift_project".to_string()
    };

    let model = parse_gift_workspace(&effective_project, gift_files, &manifest);

    vec![
        build_c4_context_container_diagram(&model),
        build_module_dependency_dag(&model),
        build_zone_security_topology(&model),
        build_domain_type_hierarchy(&model),
    ]
}

// ---------------------------------------------------------------------------
// Internal Deterministic Domain Model
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct ParsedManifest {
    package_name: Option<String>,
    package_version: Option<String>,
    workspace_members: BTreeSet<String>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TrustZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DomainTypeKind {
    Record,
    Enum,
    Alias,
}

#[derive(Debug, Clone)]
struct ParsedDomainType {
    module_name: String,
    name: String,
    kind: DomainTypeKind,
    members: Vec<(String, String)>,
    referenced_types: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct ParsedDesign {
    module_name: String,
    name: String,
    states: Vec<(String, String)>,
    events: Vec<(String, Vec<String>)>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    zone: TrustZone,
    effects: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct ParsedModule {
    name: String,
    path: String,
    imports: BTreeSet<String>,
    effects: BTreeSet<String>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFunction>,
    types: Vec<ParsedDomainType>,
}

#[derive(Debug)]
struct ParsedWorkspace {
    project_name: String,
    package_version: String,
    workspace_members: BTreeSet<String>,
    dependencies: BTreeMap<String, String>,
    modules: BTreeMap<String, ParsedModule>,
    all_declared_types: BTreeSet<String>,
}

// ---------------------------------------------------------------------------
// Lightweight Pure-Std `gift.toml` & Gift v1.0 Source Parsers
// ---------------------------------------------------------------------------

fn parse_gift_manifest(toml_src: &str) -> ParsedManifest {
    let mut out = ParsedManifest::default();
    let mut section = String::new();
    let mut collecting_members = false;
    let mut members_buf = String::new();

    for raw_line in toml_src.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        if collecting_members {
            members_buf.push(' ');
            members_buf.push_str(line);
            if line.contains(']') {
                for item in parse_toml_string_array(&members_buf) {
                    out.workspace_members.insert(item);
                }
                members_buf.clear();
                collecting_members = false;
            }
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }

        if let Some((raw_key, raw_val)) = line.split_once('=') {
            let key = raw_key.trim();
            let val = raw_val.trim();
            match section.as_str() {
                "package" => {
                    if key == "name" {
                        if let Some(s) = unquote_toml_str(val) {
                            out.package_name = Some(s);
                        }
                    } else if key == "version" {
                        if let Some(s) = unquote_toml_str(val) {
                            out.package_version = Some(s);
                        }
                    }
                }
                "workspace" => {
                    if key == "members" {
                        if val.contains(']') {
                            for item in parse_toml_string_array(val) {
                                out.workspace_members.insert(item);
                            }
                        } else {
                            collecting_members = true;
                            members_buf.clear();
                            members_buf.push_str(val);
                        }
                    }
                }
                "dependencies" => {
                    let dep_spec = extract_dep_summary(val);
                    if !key.is_empty() {
                        out.dependencies.insert(key.to_string(), dep_spec);
                    }
                }
                _ => {}
            }
        }
    }

    out
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quote = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quote {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
        } else if ch == '#' && !in_quote {
            return &line[..idx];
        }
    }
    line
}

fn unquote_toml_str(val: &str) -> Option<String> {
    let t = val.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Some(t[1..t.len() - 1].to_string())
    } else if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') {
        Some(t[1..t.len() - 1].to_string())
    } else {
        None
    }
}

fn parse_toml_string_array(raw: &str) -> Vec<String> {
    let mut items = Vec::new();
    let trimmed = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim();
    for part in trimmed.split(',') {
        if let Some(s) = unquote_toml_str(part.trim()) {
            if !s.is_empty() {
                items.push(s);
            }
        }
    }
    items
}

fn extract_dep_summary(val: &str) -> String {
    if let Some(s) = unquote_toml_str(val) {
        return s;
    }
    if val.starts_with('{') && val.ends_with('}') {
        let inner = &val[1..val.len() - 1];
        for pair in inner.split(',') {
            if let Some((k, v)) = pair.split_once('=') {
                let k = k.trim();
                if k == "version" || k == "path" {
                    if let Some(s) = unquote_toml_str(v.trim()) {
                        return s;
                    }
                }
            }
        }
    }
    "workspace".to_string()
}

fn parse_gift_workspace(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    manifest: &ParsedManifest,
) -> ParsedWorkspace {
    let mut modules: BTreeMap<String, ParsedModule> = BTreeMap::new();
    let mut all_declared_types: BTreeSet<String> = BTreeSet::new();

    for (path, src) in gift_files {
        let parsed = parse_gift_module(path, src);
        for ty in &parsed.types {
            all_declared_types.insert(ty.name.clone());
        }
        for d in &parsed.designs {
            all_declared_types.insert(d.name.clone());
        }
        modules.insert(parsed.name.clone(), parsed);
    }

    ParsedWorkspace {
        project_name: project_name.to_string(),
        package_version: manifest
            .package_version
            .clone()
            .unwrap_or_else(|| "1.0.0".to_string()),
        workspace_members: manifest.workspace_members.clone(),
        dependencies: manifest.dependencies.clone(),
        modules,
        all_declared_types,
    }
}

fn parse_gift_module(path: &str, src: &str) -> ParsedModule {
    let mod_name = extract_module_name(src).unwrap_or_else(|| {
        path.trim_end_matches(".gift")
            .rsplit('/')
            .next()
            .unwrap_or("anonymous")
            .to_string()
    });

    let mut imports = BTreeSet::new();
    let mut effects = BTreeSet::new();
    let mut designs = Vec::new();
    let mut functions = Vec::new();
    let mut types = Vec::new();

    let lines: Vec<&str> = src.lines().collect();
    let mut idx = 0usize;

    while idx < lines.len() {
        let line = strip_line_comment(lines[idx]).trim();
        if line.is_empty() {
            idx += 1;
            continue;
        }

        if let Some(rest) = strip_visibility_prefix(line).strip_prefix("use ") {
            let target = rest.trim_end_matches(';').trim();
            if !target.is_empty() {
                imports.insert(target.to_string());
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = strip_visibility_prefix(line).strip_prefix("effect ") {
            let eff_name = take_identifier(rest);
            if !eff_name.is_empty() {
                effects.insert(eff_name);
            }
            idx += 1;
            continue;
        }

        let clean = strip_visibility_prefix(line);

        if clean.starts_with("design ") {
            let (design, next_idx) = parse_design_block(&mod_name, &lines, idx);
            if let Some(d) = design {
                designs.push(d);
            }
            idx = next_idx;
            continue;
        }

        if clean.starts_with("type ")
            || clean.starts_with("record ")
            || clean.starts_with("struct ")
            || clean.starts_with("enum ")
        {
            let (ty, next_idx) = parse_type_declaration(&mod_name, &lines, idx);
            if let Some(t) = ty {
                types.push(t);
            }
            idx = next_idx;
            continue;
        }

        if clean.starts_with("fn ") || clean.starts_with("extern fn ") || clean.starts_with("extern ") {
            if let Some(func) = parse_function_signature(clean) {
                for eff in &func.effects {
                    effects.insert(eff.clone());
                }
                functions.push(func);
            }
            idx += 1;
            continue;
        }

        idx += 1;
    }

    ParsedModule {
        name: mod_name,
        path: path.to_string(),
        imports,
        effects,
        designs,
        functions,
        types,
    }
}

fn parse_design_block(
    mod_name: &str,
    lines: &[&str],
    start_idx: usize,
) -> (Option<ParsedDesign>, usize) {
    let first = strip_visibility_prefix(strip_line_comment(lines[start_idx]).trim());
    let rest = first.strip_prefix("design ").unwrap_or("");
    let name = take_identifier(rest);
    if name.is_empty() {
        return (None, start_idx + 1);
    }

    let mut depth = count_braces(first);
    let mut states = Vec::new();
    let mut events = Vec::new();
    let mut invariants = Vec::new();
    let mut idx = start_idx + 1;

    while idx < lines.len() && depth > 0 {
        let line = strip_line_comment(lines[idx]).trim();
        if !line.is_empty() {
            if let Some(srest) = line.strip_prefix("state ") {
                let decl = srest.trim_end_matches(';').trim();
                let before_eq = decl.split('=').next().unwrap_or(decl).trim();
                if let Some((sname, sty)) = before_eq.split_once(':') {
                    states.push((sname.trim().to_string(), sty.trim().to_string()));
                } else {
                    let sname = take_identifier(before_eq);
                    if !sname.is_empty() {
                        states.push((sname, "Unknown".to_string()));
                    }
                }
            } else if let Some(erest) = line.strip_prefix("on ") {
                let ev_name = take_identifier(erest);
                let param_types = extract_param_types(erest);
                if !ev_name.is_empty() {
                    events.push((ev_name, param_types));
                }
            } else if let Some(irest) = line.strip_prefix("spec ") {
                let inv = irest.trim_end_matches(';').trim();
                if !inv.is_empty() {
                    invariants.push(inv.to_string());
                }
            }
        }
        depth += count_braces(line);
        idx += 1;
    }

    (
        Some(ParsedDesign {
            module_name: mod_name.to_string(),
            name,
            states,
            events,
            invariants,
        }),
        idx,
    )
}

fn parse_type_declaration(
    mod_name: &str,
    lines: &[&str],
    start_idx: usize,
) -> (Option<ParsedDomainType>, usize) {
    let mut combined = String::new();
    let mut idx = start_idx;
    let mut brace_depth = 0i32;

    while idx < lines.len() {
        let piece = strip_line_comment(lines[idx]).trim();
        if !combined.is_empty() {
            combined.push(' ');
        }
        combined.push_str(piece);
        brace_depth += count_braces(piece);
        idx += 1;

        let done = (brace_depth <= 0 && piece.ends_with(';'))
            || (brace_depth <= 0 && piece.ends_with('}') && !combined.contains('='));
        if done {
            break;
        }
    }

    let clean = strip_visibility_prefix(combined.trim()).trim_end_matches(';').trim();

    if let Some(rest) = clean.strip_prefix("type ") {
        if let Some((lhs, rhs)) = rest.split_once('=') {
            let name = take_identifier(lhs.trim());
            let rhs = rhs.trim();
            if name.is_empty() {
                return (None, idx);
            }
            if rhs.starts_with('{') && rhs.ends_with('}') {
                let inner = &rhs[1..rhs.len() - 1];
                let (members, refs) = parse_record_fields(inner);
                return (
                    Some(ParsedDomainType {
                        module_name: mod_name.to_string(),
                        name,
                        kind: DomainTypeKind::Record,
                        members,
                        referenced_types: refs,
                    }),
                    idx,
                );
            } else if rhs.contains('|') {
                let (members, refs) = parse_pipe_enum_variants(rhs);
                return (
                    Some(ParsedDomainType {
                        module_name: mod_name.to_string(),
                        name,
                        kind: DomainTypeKind::Enum,
                        members,
                        referenced_types: refs,
                    }),
                    idx,
                );
            } else {
                let mut refs = BTreeSet::new();
                collect_type_identifiers(rhs, &mut refs);
                return (
                    Some(ParsedDomainType {
                        module_name: mod_name.to_string(),
                        name,
                        kind: DomainTypeKind::Alias,
                        members: vec![("target".to_string(), rhs.to_string())],
                        referenced_types: refs,
                    }),
                    idx,
                );
            }
        }
    } else if let Some(rest) = clean
        .strip_prefix("record ")
        .or_else(|| clean.strip_prefix("struct "))
    {
        let name = take_identifier(rest);
        if let (Some(open), Some(close)) = (rest.find('{'), rest.rfind('}')) {
            if !name.is_empty() && close > open {
                let (members, refs) = parse_record_fields(&rest[open + 1..close]);
                return (
                    Some(ParsedDomainType {
                        module_name: mod_name.to_string(),
                        name,
                        kind: DomainTypeKind::Record,
                        members,
                        referenced_types: refs,
                    }),
                    idx,
                );
            }
        }
    } else if let Some(rest) = clean.strip_prefix("enum ") {
        let name = take_identifier(rest);
        if let (Some(open), Some(close)) = (rest.find('{'), rest.rfind('}')) {
            if !name.is_empty() && close > open {
                let (members, refs) = parse_brace_enum_variants(&rest[open + 1..close]);
                return (
                    Some(ParsedDomainType {
                        module_name: mod_name.to_string(),
                        name,
                        kind: DomainTypeKind::Enum,
                        members,
                        referenced_types: refs,
                    }),
                    idx,
                );
            }
        }
    }

    (None, idx)
}

fn parse_record_fields(inner: &str) -> (Vec<(String, String)>, BTreeSet<String>) {
    let mut members = Vec::new();
    let mut refs = BTreeSet::new();
    for raw_field in split_top_level(inner, ',') {
        let field = raw_field.trim().trim_end_matches(';').trim();
        if field.is_empty() {
            continue;
        }
        if let Some((fname, fty)) = field.split_once(':') {
            let fname = fname.trim().to_string();
            let fty = fty.trim().to_string();
            collect_type_identifiers(&fty, &mut refs);
            members.push((fname, fty));
        }
    }
    (members, refs)
}

fn parse_pipe_enum_variants(rhs: &str) -> (Vec<(String, String)>, BTreeSet<String>) {
    let mut members = Vec::new();
    let mut refs = BTreeSet::new();
    for raw_var in split_top_level(rhs, '|') {
        let var = raw_var.trim();
        if var.is_empty() {
            continue;
        }
        let vname = take_identifier(var);
        if vname.is_empty() {
            continue;
        }
        let payload = var[vname.len()..].trim();
        if !payload.is_empty() {
            collect_type_identifiers(payload, &mut refs);
        }
        members.push((vname, payload.to_string()));
    }
    (members, refs)
}

fn parse_brace_enum_variants(inner: &str) -> (Vec<(String, String)>, BTreeSet<String>) {
    let mut members = Vec::new();
    let mut refs = BTreeSet::new();
    for raw_var in split_top_level(inner, ',') {
        let var = raw_var.trim();
        if var.is_empty() {
            continue;
        }
        let vname = take_identifier(var);
        if vname.is_empty() {
            continue;
        }
        let payload = var[vname.len()..].trim();
        if !payload.is_empty() {
            collect_type_identifiers(payload, &mut refs);
        }
        members.push((vname, payload.to_string()));
    }
    (members, refs)
}

fn parse_function_signature(clean_line: &str) -> Option<ParsedFunction> {
    let is_extern = clean_line.starts_with("extern ");
    let after_fn = if let Some(rest) = clean_line.strip_prefix("extern fn ") {
        rest
    } else if let Some(rest) = clean_line.strip_prefix("fn ") {
        rest
    } else if let Some(pos) = clean_line.find("fn ") {
        &clean_line[pos + 3..]
    } else {
        return None;
    };

    let name = take_identifier(after_fn);
    if name.is_empty() {
        return None;
    }

    let header = clean_line.split('{').next().unwrap_or(clean_line).trim();
    let mut effects = BTreeSet::new();

    if let Some(with_pos) = header.find(" with ") {
        let eff_clause = header[with_pos + 6..].trim().trim_end_matches(';').trim();
        for part in eff_clause.split(|c: char| c == ',' || c == '+') {
            let eff = take_identifier(part.trim());
            if !eff.is_empty() {
                effects.insert(eff);
            }
        }
    }

    let is_zone_c = is_extern
        || header.contains("HostAdapter")
        || header.contains("host_adapter")
        || header.contains("ZoneC");

    let zone = if is_zone_c {
        TrustZone::ZoneC
    } else if !effects.is_empty()
        || header.contains("IO")
        || header.contains("Db")
        || header.contains("Http")
    {
        TrustZone::ZoneB
    } else {
        TrustZone::ZoneA
    };

    Some(ParsedFunction {
        name,
        zone,
        effects,
    })
}

fn extract_module_name(src: &str) -> Option<String> {
    for raw_line in src.lines() {
        let t = strip_line_comment(raw_line).trim();
        if let Some(rest) = t.strip_prefix("module ") {
            let name = rest.trim_end_matches(';').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn strip_visibility_prefix(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix("pub ") {
        rest.trim_start()
    } else {
        line
    }
}

fn strip_line_comment(line: &str) -> &str {
    match line.find("//") {
        Some(pos) => &line[..pos],
        None => line,
    }
}

fn count_braces(line: &str) -> i32 {
    let mut delta = 0i32;
    for ch in line.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

fn take_identifier(s: &str) -> String {
    s.trim()
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

fn extract_param_types(sig_rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let (Some(open), Some(close)) = (sig_rest.find('('), sig_rest.find(')')) {
        if close > open {
            let params = &sig_rest[open + 1..close];
            for param in split_top_level(params, ',') {
                if let Some((_, ty)) = param.split_once(':') {
                    let t = ty.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                }
            }
        }
    }
    out
}

fn collect_type_identifiers(expr: &str, out: &mut BTreeSet<String>) {
    let mut current = String::new();
    for ch in expr.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch);
        } else {
            if is_upper_type_ident(&current) {
                out.insert(current.clone());
            }
            current.clear();
        }
    }
    if is_upper_type_ident(&current) {
        out.insert(current);
    }
}

fn is_upper_type_ident(s: &str) -> bool {
    let Some(first) = s.chars().next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    !matches!(
        s,
        "Int" | "Bool" | "Str" | "String" | "Decimal" | "Duration" | "Unit" | "Option" | "Result"
            | "Vec" | "List" | "Map" | "Set" | "BoundedMap" | "BoundedSet"
    )
}

fn split_top_level(input: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    for ch in input.chars() {
        match ch {
            '(' | '{' | '[' | '<' => {
                depth += 1;
                buf.push(ch);
            }
            ')' | '}' | ']' | '>' => {
                depth -= 1;
                buf.push(ch);
            }
            c if c == sep && depth == 0 => {
                parts.push(buf.clone());
                buf.clear();
            }
            _ => buf.push(ch),
        }
    }
    if !buf.trim().is_empty() {
        parts.push(buf);
    }
    parts
}

// ---------------------------------------------------------------------------
// Diagram 1: C4 Context & Container Architecture Diagram
// ---------------------------------------------------------------------------

fn build_c4_context_container_diagram(model: &ParsedWorkspace) -> ArchDiagramArtifact {
    let mut nodes_map: BTreeMap<String, (String, String, String, String)> = BTreeMap::new();
    let mut edges_set: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let total_designs: usize = model.modules.values().map(|m| m.designs.len()).sum();
    let pure_fns: usize = model
        .modules
        .values()
        .flat_map(|m| m.functions.iter())
        .filter(|f| f.zone == TrustZone::ZoneA)
        .count();
    let effect_fns: usize = model
        .modules
        .values()
        .flat_map(|m| m.functions.iter())
        .filter(|f| f.zone == TrustZone::ZoneB)
        .count();
    let host_fns: usize = model
        .modules
        .values()
        .flat_map(|m| m.functions.iter())
        .filter(|f| f.zone == TrustZone::ZoneC)
        .count();

    let sys_id = sanitize_id(&format!("sys_{}", model.project_name));
    let actor_id = "actor_client".to_string();
    let cnt_core = "cnt_core_m0".to_string();
    let cnt_dist = "cnt_dist_m2".to_string();
    let cnt_zone_c = "cnt_zone_c_host".to_string();
    let cnt_wall2 = "cnt_wall2_kernel".to_string();

    nodes_map.insert(
        actor_id.clone(),
        (
            actor_id.clone(),
            "Operator / API Client".to_string(),
            "person".to_string(),
            "actors".to_string(),
        ),
    );
    nodes_map.insert(
        cnt_core.clone(),
        (
            cnt_core.clone(),
            format!(
                "Zone A: core_m0 Pure Kernel ({total_designs} designs, {pure_fns} pure fns)"
            ),
            "container".to_string(),
            sys_id.clone(),
        ),
    );
    nodes_map.insert(
        cnt_dist.clone(),
        (
            cnt_dist.clone(),
            format!("Zone B: dist_m2 Effectful Orchestrator ({effect_fns} effectful fns)"),
            "container".to_string(),
            sys_id.clone(),
        ),
    );
    nodes_map.insert(
        cnt_zone_c.clone(),
        (
            cnt_zone_c.clone(),
            format!("Zone C: Typed HostAdapter Boundary ({host_fns} FFI adapters)"),
            "container".to_string(),
            sys_id.clone(),
        ),
    );
    nodes_map.insert(
        cnt_wall2.clone(),
        (
            cnt_wall2.clone(),
            "Wall 2 Proof & Conservation Kernel (GFC1 v2)".to_string(),
            "container".to_string(),
            sys_id.clone(),
        ),
    );

    edges_set.insert((
        actor_id.clone(),
        cnt_dist.clone(),
        "Invokes commands & queries [Gift ABI]".to_string(),
        false,
    ));
    edges_set.insert((
        cnt_dist.clone(),
        cnt_core.clone(),
        "Dispatches pure steps [Zero-Alloc Step ABI]".to_string(),
        false,
    ));
    edges_set.insert((
        cnt_core.clone(),
        cnt_wall2.clone(),
        "Verified by conservation invariants [GFC1]".to_string(),
        true,
    ));
    edges_set.insert((
        cnt_dist.clone(),
        cnt_zone_c.clone(),
        "Delegates capability effects [CPS / OneShotLease]".to_string(),
        true,
    ));

    // Attach modules as containers/components inside the system boundary.
    for (mod_name, module) in &model.modules {
        let mid = sanitize_id(&format!("c4_mod_{mod_name}"));
        let has_effect = module.functions.iter().any(|f| f.zone == TrustZone::ZoneB)
            || !module.effects.is_empty();
        let has_host = module.functions.iter().any(|f| f.zone == TrustZone::ZoneC);
        let target_cnt = if has_host {
            &cnt_zone_c
        } else if has_effect {
            &cnt_dist
        } else {
            &cnt_core
        };
        nodes_map.insert(
            mid.clone(),
            (
                mid.clone(),
                format!("Module {} ({})", mod_name, module.path),
                "component".to_string(),
                sys_id.clone(),
            ),
        );
        edges_set.insert((
            mid,
            target_cnt.clone(),
            "hosted in".to_string(),
            false,
        ));
    }

    // Derive external systems from declared effects, effectful std imports, and manifest deps.
    let mut external_systems: BTreeMap<String, String> = BTreeMap::new();
    for module in model.modules.values() {
        for eff in &module.effects {
            let eid = sanitize_id(&format!("ext_eff_{eff}"));
            external_systems.insert(eid, format!("External {eff} Service (Effect Target)"));
        }
        for imp in &module.imports {
            if let Some(sub) = imp.strip_prefix("std.") {
                let first_seg = sub.split('.').next().unwrap_or(sub);
                if matches!(first_seg, "db" | "http" | "net" | "fs" | "clock" | "io") {
                    let eid = sanitize_id(&format!("ext_std_{first_seg}"));
                    external_systems.insert(
                        eid,
                        format!("External Host Runtime: std.{first_seg}"),
                    );
                }
            }
        }
    }
    for (dep_name, dep_ver) in &model.dependencies {
        let eid = sanitize_id(&format!("ext_dep_{dep_name}"));
        external_systems.insert(eid, format!("External Package: {dep_name} ({dep_ver})"));
    }
    if external_systems.is_empty() {
        external_systems.insert(
            "ext_gift_sysroot".to_string(),
            "Gift v1.0 Offline Sysroot & Runtime".to_string(),
        );
    }

    for (eid, elabel) in &external_systems {
        nodes_map.insert(
            eid.clone(),
            (
                eid.clone(),
                elabel.clone(),
                "external_system".to_string(),
                "external".to_string(),
            ),
        );
        edges_set.insert((
            cnt_zone_c.clone(),
            eid.clone(),
            "Taint-checked HostAdapter bridge".to_string(),
            true,
        ));
    }

    let nodes: Vec<(String, String, String, String)> = nodes_map.into_values().collect();
    let edges: Vec<(String, String, String, bool)> = edges_set.into_iter().collect();

    let mermaid = render_c4_mermaid(&model.project_name, &sys_id, &nodes, &edges);
    let dot = render_clustered_dot(
        "arch_c4_context_container",
        &format!("C4 Context & Container Architecture — {}", model.project_name),
        "TB",
        &nodes,
        &edges,
    );
    let plantuml = render_c4_plantuml(&model.project_name, &sys_id, &nodes, &edges);
    let structurizr = render_structurizr_dsl(model, &sys_id, &nodes, &edges);

    ArchDiagramArtifact {
        id: "arch_c4_context_container".to_string(),
        title: "C4 Context & Container Architecture Diagram".to_string(),
        purpose: "Models system actors, Gift runtime containers (core_m0 pure kernel, dist_m2 effectful orchestrator, Zone C host adapter, Wall 2 proof kernel), and external systems in C4 Level 1+2 notation.".to_string(),
        nodes,
        edges,
        mermaid,
        dot,
        plantuml,
        structurizr_dsl: Some(structurizr),
    }
}

fn render_c4_mermaid(
    project_name: &str,
    sys_id: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("flowchart TB\n");
    out.push_str("    %% C4 Context & Container Architecture\n");

    out.push_str("    subgraph cluster_actors [\"Actors\"]\n");
    for (id, label, kind, group) in nodes {
        if group == "actors" {
            out.push_str(&format!(
                "        {id}[\"<<{kind}>>\\n{}\"]\n",
                escape_mermaid(label)
            ));
        }
    }
    out.push_str("    end\n");

    out.push_str(&format!(
        "    subgraph {sys_id} [\"System Boundary: {}\"]\n",
        escape_mermaid(project_name)
    ));
    for (id, label, kind, group) in nodes {
        if group == sys_id {
            out.push_str(&format!(
                "        {id}[\"<<{kind}>>\\n{}\"]\n",
                escape_mermaid(label)
            ));
        }
    }
    out.push_str("    end\n");

    out.push_str("    subgraph cluster_external [\"External Systems & Packages\"]\n");
    for (id, label, kind, group) in nodes {
        if group == "external" {
            out.push_str(&format!(
                "        {id}[\"<<{kind}>>\\n{}\"]\n",
                escape_mermaid(label)
            ));
        }
    }
    out.push_str("    end\n");

    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "-.->" } else { "-->" };
        out.push_str(&format!(
            "    {from} {arrow}|\"{}\"| {to}\n",
            escape_mermaid(label)
        ));
    }
    out
}

fn render_c4_plantuml(
    project_name: &str,
    sys_id: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("@startuml\n");
    out.push_str(&format!(
        "title C4 Context & Container Architecture - {}\n",
        escape_plantuml(project_name)
    ));
    out.push_str("skinparam shadowing false\n");
    out.push_str("skinparam componentStyle rectangle\n\n");

    for (id, label, _, group) in nodes {
        if group == "actors" {
            out.push_str(&format!(
                "actor \"{}\" as {id} <<Person>>\n",
                escape_plantuml(label)
            ));
        }
    }

    out.push_str(&format!(
        "\npackage \"{}\" <<System Boundary>> {{\n",
        escape_plantuml(project_name)
    ));
    for (id, label, kind, group) in nodes {
        if group == sys_id {
            out.push_str(&format!(
                "  component \"{}\" as {id} <<{kind}>>\n",
                escape_plantuml(label)
            ));
        }
    }
    out.push_str("}\n\n");

    for (id, label, _, group) in nodes {
        if group == "external" {
            out.push_str(&format!(
                "cloud \"{}\" as {id} <<External System>>\n",
                escape_plantuml(label)
            ));
        }
    }

    out.push('\n');
    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "..>" } else { "-->" };
        out.push_str(&format!(
            "{from} {arrow} {to} : {}\n",
            escape_plantuml(label)
        ));
    }
    out.push_str("@enduml\n");
    out
}

fn render_structurizr_dsl(
    model: &ParsedWorkspace,
    sys_id: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "workspace \"{}\" \"C4 Context & Container Architecture for {} v{}\" {{\n",
        escape_dsl(&model.project_name),
        escape_dsl(&model.project_name),
        escape_dsl(&model.package_version)
    ));
    out.push_str("    model {\n");

    for (id, label, _, group) in nodes {
        if group == "actors" {
            out.push_str(&format!(
                "        {id} = person \"{}\" \"Interacts with {}\"\n",
                escape_dsl(label),
                escape_dsl(&model.project_name)
            ));
        }
    }

    out.push_str(&format!(
        "        {sys_id} = softwareSystem \"{}\" \"Pure Unified Gift v1.0 System\" {{\n",
        escape_dsl(&model.project_name)
    ));
    for (id, label, kind, group) in nodes {
        if group == sys_id {
            let tech = if kind == "component" {
                "Gift v1.0 Module"
            } else {
                "Gift v1.0 / Rust 2024"
            };
            out.push_str(&format!(
                "            {id} = container \"{}\" \"Gift {kind}\" \"{tech}\"\n",
                escape_dsl(label)
            ));
        }
    }
    out.push_str("        }\n");

    for (id, label, _, group) in nodes {
        if group == "external" {
            out.push_str(&format!(
                "        {id} = softwareSystem \"{}\" \"External dependency or effect target\" \"External\"\n",
                escape_dsl(label)
            ));
        }
    }

    out.push('\n');
    for (from, to, label, dashed) in edges {
        let proto = if *dashed { "Async / Boundary" } else { "Sync" };
        out.push_str(&format!(
            "        {from} -> {to} \"{}\" \"{proto}\"\n",
            escape_dsl(label)
        ));
    }

    out.push_str("    }\n");
    out.push_str("    views {\n");
    out.push_str(&format!(
        "        systemContext {sys_id} \"SystemContext\" {{\n"
    ));
    out.push_str("            include *\n");
    out.push_str("            autoLayout\n");
    out.push_str("        }\n");
    out.push_str(&format!("        container {sys_id} \"Containers\" {{\n"));
    out.push_str("            include *\n");
    out.push_str("            autoLayout\n");
    out.push_str("        }\n");
    out.push_str("        styles {\n");
    out.push_str("            element \"Person\" {\n                shape Person\n                background #08427b\n                color #ffffff\n            }\n");
    out.push_str("            element \"Container\" {\n                shape RoundedBox\n                background #438dd5\n                color #ffffff\n            }\n");
    out.push_str("            element \"External\" {\n                background #999999\n                color #ffffff\n            }\n");
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

// ---------------------------------------------------------------------------
// Diagram 2: Module & Package Dependency DAG
// ---------------------------------------------------------------------------

fn build_module_dependency_dag(model: &ParsedWorkspace) -> ArchDiagramArtifact {
    let mut nodes_map: BTreeMap<String, (String, String, String, String)> = BTreeMap::new();
    let mut edges_set: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let root_id = sanitize_id(&format!("pkg_{}", model.project_name));
    nodes_map.insert(
        root_id.clone(),
        (
            root_id.clone(),
            format!("package {} ({})", model.project_name, model.package_version),
            "package".to_string(),
            "workspace".to_string(),
        ),
    );

    for member in &model.workspace_members {
        let wid = sanitize_id(&format!("ws_{member}"));
        nodes_map.insert(
            wid.clone(),
            (
                wid.clone(),
                format!("workspace::{member}"),
                "workspace_member".to_string(),
                "workspace".to_string(),
            ),
        );
        edges_set.insert((
            root_id.clone(),
            wid,
            "workspace member".to_string(),
            false,
        ));
    }

    for (dep_name, dep_ver) in &model.dependencies {
        let did = sanitize_id(&format!("dep_{dep_name}"));
        let group = if dep_name == "std" {
            "stdlib"
        } else {
            "workspace"
        };
        nodes_map.insert(
            did.clone(),
            (
                did.clone(),
                format!("dep::{dep_name} ({dep_ver})"),
                "dependency".to_string(),
                group.to_string(),
            ),
        );
        edges_set.insert((
            root_id.clone(),
            did,
            "manifest dep".to_string(),
            true,
        ));
    }

    for (mod_name, module) in &model.modules {
        let mid = sanitize_id(&format!("mod_{mod_name}"));
        nodes_map.insert(
            mid.clone(),
            (
                mid.clone(),
                format!("module {} ({})", mod_name, module.path),
                "module".to_string(),
                "local".to_string(),
            ),
        );
        edges_set.insert((
            root_id.clone(),
            mid.clone(),
            "owns module".to_string(),
            false,
        ));

        for imp in &module.imports {
            let root_seg = imp.split('.').next().unwrap_or(imp);
            if imp == "std" || imp.starts_with("std.") {
                let sid = sanitize_id(&format!("std_{imp}"));
                nodes_map.entry(sid.clone()).or_insert_with(|| {
                    (
                        sid.clone(),
                        format!("stdlib::{imp}"),
                        "stdlib".to_string(),
                        "stdlib".to_string(),
                    )
                });
                edges_set.insert((mid.clone(), sid, "use (stdlib)".to_string(), true));
            } else if model.modules.contains_key(imp) {
                let tid = sanitize_id(&format!("mod_{imp}"));
                edges_set.insert((mid.clone(), tid, "use (local)".to_string(), false));
            } else if model.workspace_members.contains(root_seg) {
                let wid = sanitize_id(&format!("ws_{root_seg}"));
                nodes_map.entry(wid.clone()).or_insert_with(|| {
                    (
                        wid.clone(),
                        format!("workspace::{root_seg}"),
                        "workspace_member".to_string(),
                        "workspace".to_string(),
                    )
                });
                edges_set.insert((mid.clone(), wid, "use (workspace)".to_string(), false));
            } else if model.dependencies.contains_key(root_seg) {
                let did = sanitize_id(&format!("dep_{root_seg}"));
                edges_set.insert((mid.clone(), did, "use (dependency)".to_string(), true));
            } else {
                let lid = sanitize_id(&format!("mod_{imp}"));
                nodes_map.entry(lid.clone()).or_insert_with(|| {
                    (
                        lid.clone(),
                        format!("module {imp}"),
                        "module".to_string(),
                        "local".to_string(),
                    )
                });
                edges_set.insert((mid.clone(), lid, "use (local)".to_string(), false));
            }
        }
    }

    let nodes: Vec<(String, String, String, String)> = nodes_map.into_values().collect();
    let edges: Vec<(String, String, String, bool)> = edges_set.into_iter().collect();

    let group_titles = [
        ("workspace", "Workspace & Packages"),
        ("local", "Local Gift Modules"),
        ("stdlib", "Gift Standard Library (stdlib)"),
    ];

    let mermaid = render_grouped_mermaid("LR", &group_titles, &nodes, &edges);
    let dot = render_clustered_dot(
        "arch_module_dependency_dag",
        &format!("Module & Package Dependency DAG — {}", model.project_name),
        "LR",
        &nodes,
        &edges,
    );
    let plantuml = render_grouped_plantuml(
        &format!("Module & Package Dependency DAG - {}", model.project_name),
        &group_titles,
        &nodes,
        &edges,
    );

    ArchDiagramArtifact {
        id: "arch_module_dependency_dag".to_string(),
        title: "Module & Package Dependency DAG".to_string(),
        purpose: "Projects Gift module imports, workspace members, and external package dependencies into a deterministic DAG grouped by workspace, local, and stdlib layers.".to_string(),
        nodes,
        edges,
        mermaid,
        dot,
        plantuml,
        structurizr_dsl: None,
    }
}

// ---------------------------------------------------------------------------
// Diagram 3: Zone A/B/C Deployment & Security Boundary Topology
// ---------------------------------------------------------------------------

fn build_zone_security_topology(model: &ParsedWorkspace) -> ArchDiagramArtifact {
    let mut nodes_map: BTreeMap<String, (String, String, String, String)> = BTreeMap::new();
    let mut edges_set: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let gate_a = "zone_a_core_m0_gate".to_string();
    let gate_b = "zone_b_dist_m2_gate".to_string();
    let gate_c = "zone_c_host_adapter_gate".to_string();

    nodes_map.insert(
        gate_a.clone(),
        (
            gate_a.clone(),
            "Zone A: core_m0 Pure Kernel (Wall 2 / Zero-Alloc)".to_string(),
            "security_gate".to_string(),
            "zone_a_core_m0".to_string(),
        ),
    );
    nodes_map.insert(
        gate_b.clone(),
        (
            gate_b.clone(),
            "Zone B: dist_m2 Effectful Runtime (CPS / Capability-Scoped)".to_string(),
            "security_gate".to_string(),
            "zone_b_dist_m2".to_string(),
        ),
    );
    nodes_map.insert(
        gate_c.clone(),
        (
            gate_c.clone(),
            "Zone C: Typed HostAdapter (Ingress Taint & Panic Containment)".to_string(),
            "security_gate".to_string(),
            "zone_c_host_adapter".to_string(),
        ),
    );

    edges_set.insert((
        gate_b.clone(),
        gate_a.clone(),
        "Zero-Contamination Pure Step ABI".to_string(),
        true,
    ));
    edges_set.insert((
        gate_b.clone(),
        gate_c.clone(),
        "Taint-Checked Capability Bridge".to_string(),
        true,
    ));

    for (mod_name, module) in &model.modules {
        for design in &module.designs {
            let did = sanitize_id(&format!("z_design_{mod_name}_{}", design.name));
            nodes_map.insert(
                did.clone(),
                (
                    did.clone(),
                    format!(
                        "design {}::{} ({} states, {} specs)",
                        mod_name,
                        design.name,
                        design.states.len(),
                        design.invariants.len()
                    ),
                    "design".to_string(),
                    "zone_a_core_m0".to_string(),
                ),
            );
            edges_set.insert((did, gate_a.clone(), "verified by Wall 2".to_string(), false));
        }

        for eff in &module.effects {
            let eid = sanitize_id(&format!("z_eff_{eff}"));
            nodes_map.entry(eid.clone()).or_insert_with(|| {
                (
                    eid.clone(),
                    format!("effect {eff}"),
                    "effect".to_string(),
                    "zone_b_dist_m2".to_string(),
                )
            });
            edges_set.insert((
                eid.clone(),
                gate_b.clone(),
                "dispatched in dist_m2".to_string(),
                false,
            ));

            let adapter_id = sanitize_id(&format!("z_adapter_{eff}"));
            nodes_map.entry(adapter_id.clone()).or_insert_with(|| {
                (
                    adapter_id.clone(),
                    format!("HostAdapter<{eff}>"),
                    "host_adapter".to_string(),
                    "zone_c_host_adapter".to_string(),
                )
            });
            edges_set.insert((
                eid,
                adapter_id.clone(),
                "handled across Zone B->C".to_string(),
                true,
            ));
            edges_set.insert((
                adapter_id,
                gate_c.clone(),
                "panic-contained FFI".to_string(),
                true,
            ));
        }

        for func in &module.functions {
            let fid = sanitize_id(&format!("z_fn_{mod_name}_{}", func.name));
            let (group, gate, edge_label, dashed) = match func.zone {
                TrustZone::ZoneA => (
                    "zone_a_core_m0",
                    &gate_a,
                    "pure execution",
                    false,
                ),
                TrustZone::ZoneB => (
                    "zone_b_dist_m2",
                    &gate_b,
                    "effectful execution",
                    false,
                ),
                TrustZone::ZoneC => (
                    "zone_c_host_adapter",
                    &gate_c,
                    "FFI host boundary",
                    true,
                ),
            };
            nodes_map.insert(
                fid.clone(),
                (
                    fid.clone(),
                    format!("fn {}::{}", mod_name, func.name),
                    "function".to_string(),
                    group.to_string(),
                ),
            );
            edges_set.insert((fid.clone(), gate.clone(), edge_label.to_string(), dashed));

            for eff in &func.effects {
                let eid = sanitize_id(&format!("z_eff_{eff}"));
                edges_set.insert((fid.clone(), eid, format!("with {eff}"), false));
            }
        }
    }

    let nodes: Vec<(String, String, String, String)> = nodes_map.into_values().collect();
    let edges: Vec<(String, String, String, bool)> = edges_set.into_iter().collect();

    let group_titles = [
        ("zone_a_core_m0", "Zone A: core_m0 Pure (Wall 2 Verified)"),
        ("zone_b_dist_m2", "Zone B: dist_m2 Effectful (Capability-Scoped)"),
        ("zone_c_host_adapter", "Zone C: HostAdapter FFI (Taint & Panic Barrier)"),
    ];

    let mermaid = render_grouped_mermaid("TB", &group_titles, &nodes, &edges);
    let dot = render_clustered_dot(
        "arch_zone_security_topology",
        &format!(
            "Zone A/B/C Deployment & Security Boundary Topology — {}",
            model.project_name
        ),
        "TB",
        &nodes,
        &edges,
    );
    let plantuml = render_grouped_plantuml(
        &format!(
            "Zone A/B/C Deployment & Security Boundary Topology - {}",
            model.project_name
        ),
        &group_titles,
        &nodes,
        &edges,
    );

    ArchDiagramArtifact {
        id: "arch_zone_security_topology".to_string(),
        title: "Zone A/B/C Deployment & Security Boundary Topology".to_string(),
        purpose: "Maps Gift designs, functions, algebraic effects, and host adapters onto the three-tier trust architecture: Zone A (core_m0 Pure), Zone B (dist_m2 Effectful), and Zone C (HostAdapter FFI).".to_string(),
        nodes,
        edges,
        mermaid,
        dot,
        plantuml,
        structurizr_dsl: None,
    }
}

// ---------------------------------------------------------------------------
// Diagram 4: Domain Type & Record/Enum Class Hierarchy Diagram
// ---------------------------------------------------------------------------

struct ClassBox {
    id: String,
    name: String,
    kind: String,
    module_name: String,
    lines: Vec<String>,
}

fn build_domain_type_hierarchy(model: &ParsedWorkspace) -> ArchDiagramArtifact {
    let mut nodes_map: BTreeMap<String, (String, String, String, String)> = BTreeMap::new();
    let mut edges_set: BTreeSet<(String, String, String, bool)> = BTreeSet::new();
    let mut class_boxes: BTreeMap<String, ClassBox> = BTreeMap::new();
    let mut type_name_to_id: BTreeMap<String, String> = BTreeMap::new();

    for module in model.modules.values() {
        for ty in &module.types {
            let tid = sanitize_id(&format!("type_{}", ty.name));
            type_name_to_id.insert(ty.name.clone(), tid);
        }
        for d in &module.designs {
            let did = sanitize_id(&format!("type_{}", d.name));
            type_name_to_id.insert(d.name.clone(), did);
        }
    }

    for module in model.modules.values() {
        for ty in &module.types {
            let tid = sanitize_id(&format!("type_{}", ty.name));
            let kind_str = match ty.kind {
                DomainTypeKind::Record => "record",
                DomainTypeKind::Enum => "enum",
                DomainTypeKind::Alias => "alias",
            };
            let mut box_lines = Vec::new();
            for (mname, mty) in &ty.members {
                if mty.is_empty() {
                    box_lines.push(mname.clone());
                } else {
                    box_lines.push(format!("{mname}: {mty}"));
                }
            }
            let summary_label = if box_lines.is_empty() {
                format!("<<{kind_str}>> {}", ty.name)
            } else {
                format!("<<{kind_str}>> {} ({} members)", ty.name, box_lines.len())
            };
            nodes_map.insert(
                tid.clone(),
                (
                    tid.clone(),
                    summary_label,
                    kind_str.to_string(),
                    ty.module_name.clone(),
                ),
            );
            class_boxes.insert(
                tid.clone(),
                ClassBox {
                    id: tid.clone(),
                    name: ty.name.clone(),
                    kind: kind_str.to_string(),
                    module_name: ty.module_name.clone(),
                    lines: box_lines,
                },
            );

            for ref_name in &ty.referenced_types {
                if ref_name == &ty.name {
                    continue;
                }
                if let Some(target_id) = type_name_to_id.get(ref_name) {
                    let (rel_label, dashed) = match ty.kind {
                        DomainTypeKind::Record => (format!("has {ref_name}"), false),
                        DomainTypeKind::Enum => (format!("variant uses {ref_name}"), true),
                        DomainTypeKind::Alias => ("alias of".to_string(), true),
                    };
                    edges_set.insert((tid.clone(), target_id.clone(), rel_label, dashed));
                }
            }
        }

        for d in &module.designs {
            let did = sanitize_id(&format!("type_{}", d.name));
            let mut box_lines = Vec::new();
            for (sname, sty) in &d.states {
                box_lines.push(format!("state {sname}: {sty}"));
                let mut refs = BTreeSet::new();
                collect_type_identifiers(sty, &mut refs);
                for r in refs {
                    if r != d.name {
                        if let Some(target_id) = type_name_to_id.get(&r) {
                            edges_set.insert((
                                did.clone(),
                                target_id.clone(),
                                format!("state {sname}"),
                                false,
                            ));
                        }
                    }
                }
            }
            for (ev_name, param_tys) in &d.events {
                box_lines.push(format!("on {ev_name}()"));
                for pty in param_tys {
                    let mut refs = BTreeSet::new();
                    collect_type_identifiers(pty, &mut refs);
                    for r in refs {
                        if r != d.name {
                            if let Some(target_id) = type_name_to_id.get(&r) {
                                edges_set.insert((
                                    did.clone(),
                                    target_id.clone(),
                                    format!("event {ev_name}"),
                                    true,
                                ));
                            }
                        }
                    }
                }
            }
            for inv in &d.invariants {
                box_lines.push(format!("spec {inv}"));
            }

            nodes_map.insert(
                did.clone(),
                (
                    did.clone(),
                    format!("<<design>> {} ({} states)", d.name, d.states.len()),
                    "design".to_string(),
                    d.module_name.clone(),
                ),
            );
            class_boxes.insert(
                did.clone(),
                ClassBox {
                    id: did,
                    name: d.name.clone(),
                    kind: "design".to_string(),
                    module_name: d.module_name.clone(),
                    lines: box_lines,
                },
            );
        }
    }

    if nodes_map.is_empty() && model.all_declared_types.is_empty() {
        let placeholder_id = "type_domain_root".to_string();
        nodes_map.insert(
            placeholder_id.clone(),
            (
                placeholder_id.clone(),
                format!("<<domain>> {} (no declared types)", model.project_name),
                "record".to_string(),
                "root".to_string(),
            ),
        );
        class_boxes.insert(
            placeholder_id.clone(),
            ClassBox {
                id: placeholder_id,
                name: format!("{}Domain", sanitize_id(&model.project_name)),
                kind: "record".to_string(),
                module_name: "root".to_string(),
                lines: Vec::new(),
            },
        );
    }

    let nodes: Vec<(String, String, String, String)> = nodes_map.into_values().collect();
    let edges: Vec<(String, String, String, bool)> = edges_set.into_iter().collect();

    let mermaid = render_class_mermaid(&class_boxes, &edges);
    let dot = render_class_dot(&model.project_name, &class_boxes, &edges);
    let plantuml = render_class_plantuml(&model.project_name, &class_boxes, &edges);

    ArchDiagramArtifact {
        id: "arch_domain_type_hierarchy".to_string(),
        title: "Domain Type & Record/Enum Class Hierarchy Diagram".to_string(),
        purpose: "Visualizes Gift domain records, algebraic sum/enum types, type aliases, and design state entities along with their fields, variants, and composition relationships.".to_string(),
        nodes,
        edges,
        mermaid,
        dot,
        plantuml,
        structurizr_dsl: None,
    }
}

fn render_class_mermaid(
    boxes: &BTreeMap<String, ClassBox>,
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("classDiagram\n");
    for cb in boxes.values() {
        out.push_str(&format!("    class {} {{\n", cb.id));
        out.push_str(&format!("        <<{}>>\n", cb.kind));
        for line in &cb.lines {
            out.push_str(&format!("        {}\n", escape_mermaid(line)));
        }
        out.push_str("    }\n");
    }
    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "..>" } else { "*--" };
        out.push_str(&format!(
            "    {from} {arrow} {to} : {}\n",
            escape_mermaid(label)
        ));
    }
    out
}

fn render_class_dot(
    project_name: &str,
    boxes: &BTreeMap<String, ClassBox>,
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("digraph arch_domain_type_hierarchy {\n");
    out.push_str("    rankdir=TB;\n");
    out.push_str(&format!(
        "    label=\"Domain Type & Record/Enum Class Hierarchy — {}\";\n",
        escape_dot(project_name)
    ));
    out.push_str("    node [shape=record, fontname=\"Helvetica\"];\n");

    let mut by_mod: BTreeMap<String, Vec<&ClassBox>> = BTreeMap::new();
    for cb in boxes.values() {
        by_mod.entry(cb.module_name.clone()).or_default().push(cb);
    }

    for (mod_name, items) in &by_mod {
        let cid = sanitize_id(&format!("cluster_mod_{mod_name}"));
        out.push_str(&format!("    subgraph {cid} {{\n"));
        out.push_str(&format!(
            "        label=\"module {}\";\n",
            escape_dot(mod_name)
        ));
        for cb in items {
            let body = if cb.lines.is_empty() {
                String::new()
            } else {
                let joined = cb
                    .lines
                    .iter()
                    .map(|l| escape_dot_record(l))
                    .collect::<Vec<_>>()
                    .join("\\l");
                format!("|{joined}\\l")
            };
            out.push_str(&format!(
                "        {} [label=\"{{&lt;&lt;{}&gt;&gt; {}{body}}}\"];\n",
                cb.id,
                escape_dot_record(&cb.kind),
                escape_dot_record(&cb.name)
            ));
        }
        out.push_str("    }\n");
    }

    for (from, to, label, dashed) in edges {
        let style = if *dashed { ", style=dashed" } else { "" };
        out.push_str(&format!(
            "    {from} -> {to} [label=\"{}\"{style}];\n",
            escape_dot(label)
        ));
    }
    out.push_str("}\n");
    out
}

fn render_class_plantuml(
    project_name: &str,
    boxes: &BTreeMap<String, ClassBox>,
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("@startuml\n");
    out.push_str(&format!(
        "title Domain Type & Record/Enum Class Hierarchy - {}\n",
        escape_plantuml(project_name)
    ));
    out.push_str("skinparam shadowing false\n\n");

    for cb in boxes.values() {
        let decl = if cb.kind == "enum" {
            format!("enum \"{}\" as {}", escape_plantuml(&cb.name), cb.id)
        } else {
            format!(
                "class \"{}\" as {} <<{}>>",
                escape_plantuml(&cb.name),
                cb.id,
                cb.kind
            )
        };
        out.push_str(&format!("{decl} {{\n"));
        for line in &cb.lines {
            out.push_str(&format!("  {}\n", escape_plantuml(line)));
        }
        out.push_str("}\n");
    }

    out.push('\n');
    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "..>" } else { "*--" };
        out.push_str(&format!(
            "{from} {arrow} {to} : {}\n",
            escape_plantuml(label)
        ));
    }
    out.push_str("@enduml\n");
    out
}

// ---------------------------------------------------------------------------
// Shared Deterministic Renderers & Escaping Helpers
// ---------------------------------------------------------------------------

fn render_grouped_mermaid(
    direction: &str,
    group_titles: &[(&str, &str)],
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("flowchart {direction}\n"));

    let mut rendered_groups: BTreeSet<&str> = BTreeSet::new();
    for (group_key, group_title) in group_titles {
        rendered_groups.insert(group_key);
        let group_nodes: Vec<&(String, String, String, String)> = nodes
            .iter()
            .filter(|(_, _, _, g)| g == group_key)
            .collect();
        if group_nodes.is_empty() {
            continue;
        }
        let cid = sanitize_id(&format!("cluster_{group_key}"));
        out.push_str(&format!(
            "    subgraph {cid} [\"{}\"]\n",
            escape_mermaid(group_title)
        ));
        for (id, label, _, _) in group_nodes {
            out.push_str(&format!(
                "        {id}[\"{}\"]\n",
                escape_mermaid(label)
            ));
        }
        out.push_str("    end\n");
    }

    for (id, label, _, group) in nodes {
        if !rendered_groups.contains(group.as_str()) {
            out.push_str(&format!("    {id}[\"{}\"]\n", escape_mermaid(label)));
        }
    }

    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "-.->" } else { "-->" };
        out.push_str(&format!(
            "    {from} {arrow}|\"{}\"| {to}\n",
            escape_mermaid(label)
        ));
    }
    out
}

fn render_clustered_dot(
    graph_id: &str,
    title: &str,
    rankdir: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("digraph {} {{\n", sanitize_id(graph_id)));
    out.push_str(&format!("    rankdir={rankdir};\n"));
    out.push_str(&format!("    label=\"{}\";\n", escape_dot(title)));
    out.push_str("    node [shape=box, style=rounded, fontname=\"Helvetica\"];\n");

    let mut by_group: BTreeMap<String, Vec<&(String, String, String, String)>> = BTreeMap::new();
    for n in nodes {
        by_group.entry(n.3.clone()).or_default().push(n);
    }

    for (group, members) in &by_group {
        let cid = sanitize_id(&format!("cluster_{group}"));
        out.push_str(&format!("    subgraph {cid} {{\n"));
        out.push_str(&format!("        label=\"{}\";\n", escape_dot(group)));
        out.push_str("        style=\"rounded,dashed\";\n");
        for (id, label, _, _) in members {
            out.push_str(&format!(
                "        {id} [label=\"{}\"];\n",
                escape_dot(label)
            ));
        }
        out.push_str("    }\n");
    }

    for (from, to, label, dashed) in edges {
        let style = if *dashed { ", style=dashed" } else { "" };
        out.push_str(&format!(
            "    {from} -> {to} [label=\"{}\"{style}];\n",
            escape_dot(label)
        ));
    }
    out.push_str("}\n");
    out
}

fn render_grouped_plantuml(
    title: &str,
    group_titles: &[(&str, &str)],
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    out.push_str("@startuml\n");
    out.push_str(&format!("title {}\n", escape_plantuml(title)));
    out.push_str("skinparam shadowing false\n\n");

    let mut rendered_groups: BTreeSet<&str> = BTreeSet::new();
    for (group_key, group_title) in group_titles {
        rendered_groups.insert(group_key);
        let group_nodes: Vec<&(String, String, String, String)> = nodes
            .iter()
            .filter(|(_, _, _, g)| g == group_key)
            .collect();
        if group_nodes.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "package \"{}\" {{\n",
            escape_plantuml(group_title)
        ));
        for (id, label, kind, _) in group_nodes {
            out.push_str(&format!(
                "  component \"{}\" as {id} <<{kind}>>\n",
                escape_plantuml(label)
            ));
        }
        out.push_str("}\n");
    }

    for (id, label, kind, group) in nodes {
        if !rendered_groups.contains(group.as_str()) {
            out.push_str(&format!(
                "component \"{}\" as {id} <<{kind}>>\n",
                escape_plantuml(label)
            ));
        }
    }

    out.push('\n');
    for (from, to, label, dashed) in edges {
        let arrow = if *dashed { "..>" } else { "-->" };
        out.push_str(&format!(
            "{from} {arrow} {to} : {}\n",
            escape_plantuml(label)
        ));
    }
    out.push_str("@enduml\n");
    out
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("n_{out}")
    } else {
        out
    }
}

fn escape_mermaid(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "'")
        .replace('\n', " ")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn escape_dot_record(s: &str) -> String {
    escape_dot(s)
        .replace('{', "\\{")
        .replace('}', "\\}")
        .replace('|', "\\|")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_plantuml(s: &str) -> String {
    s.replace('"', "'").replace('\n', " ")
}

fn escape_dsl(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', " ")
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_workspace_files() -> (BTreeMap<String, String>, &'static str) {
        let mut files = BTreeMap::new();
        files.insert(
            "src/domain.gift".to_string(),
            r#"
module domain;
use std.collections;

type OrderStatus = Draft | Paid | Shipped | Refunded;
type Order = { status: OrderStatus, amount: Int, paid: Int };
type OrderSnapshot = Order;

design VaultEngine {
    state latest_order: Order;
    state balance: Int = 1000;
    on Deposit(amt: Int) when amt > 0 {
        balance = balance +? amt;
    }
    on ApplyOrder(ord: Order) {
        latest_order = ord;
    }
    spec conserves balance >= 0;
}
"#
            .to_string(),
        );

        files.insert(
            "src/service.gift".to_string(),
            r#"
module service;
use domain;
use std.db;
use billing;

effect Db;
effect Http;

fn pure_fee(amount: Int) -> Int {
    return amount / 100;
}

fn settle_order(ord: Order) -> Int with Db, Http {
    return pure_fee(ord.amount);
}

extern fn bridge_bank_gateway(payload: Int) -> Int;
"#
            .to_string(),
        );

        let toml = r#"
[package]
name = "flagship_ledger"
version = "1.2.0"

[workspace]
members = ["domain", "service", "billing"]

[dependencies]
std = { version = "1.0.0" }
audit_log = "0.4.0"
"#;

        (files, toml)
    }

    #[test]
    fn generates_all_four_diagrams_deterministically() {
        let (files, toml) = sample_workspace_files();
        let first = generate_arch_diagrams("flagship_ledger", &files, Some(toml));
        let second = generate_arch_diagrams("flagship_ledger", &files, Some(toml));

        assert_eq!(first, second);
        assert_eq!(first.len(), 4);

        let ids: Vec<&str> = first.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "arch_c4_context_container",
                "arch_module_dependency_dag",
                "arch_zone_security_topology",
                "arch_domain_type_hierarchy",
            ]
        );

        for artifact in &first {
            assert!(!artifact.title.is_empty());
            assert!(!artifact.purpose.is_empty());
            assert!(!artifact.nodes.is_empty());
            assert!(!artifact.mermaid.is_empty());
            assert!(!artifact.dot.is_empty());
            assert!(!artifact.plantuml.is_empty());
            assert!(artifact.plantuml.starts_with("@startuml"));
            assert!(artifact.plantuml.trim_end().ends_with("@enduml"));
        }
    }

    #[test]
    fn c4_diagram_includes_structurizr_dsl_and_containers() {
        let (files, toml) = sample_workspace_files();
        let diagrams = generate_arch_diagrams("flagship_ledger", &files, Some(toml));
        let c4 = &diagrams[0];

        let dsl = c4
            .structurizr_dsl
            .as_ref()
            .expect("C4 diagram must emit Structurizr DSL");
        assert!(dsl.contains("workspace \"flagship_ledger\""));
        assert!(dsl.contains("softwareSystem \"flagship_ledger\""));
        assert!(dsl.contains("Zone A: core_m0 Pure Kernel"));
        assert!(dsl.contains("Zone B: dist_m2 Effectful Orchestrator"));
        assert!(dsl.contains("Zone C: Typed HostAdapter Boundary"));
        assert!(dsl.contains("systemContext"));
        assert!(dsl.contains("container "));
        assert!(dsl.contains("External Db Service"));
        assert!(dsl.contains("External Package: audit_log"));

        assert!(c4.mermaid.contains("flowchart TB"));
        assert!(c4.dot.contains("digraph arch_c4_context_container"));
        assert!(c4.plantuml.contains("<<System Boundary>>"));

        // Non-C4 diagrams should not emit Structurizr DSL.
        assert!(diagrams[1].structurizr_dsl.is_none());
        assert!(diagrams[2].structurizr_dsl.is_none());
        assert!(diagrams[3].structurizr_dsl.is_none());
    }

    #[test]
    fn module_dag_groups_workspace_local_and_stdlib() {
        let (files, toml) = sample_workspace_files();
        let diagrams = generate_arch_diagrams("flagship_ledger", &files, Some(toml));
        let dag = &diagrams[1];

        let groups: BTreeSet<&str> = dag.nodes.iter().map(|n| n.3.as_str()).collect();
        assert!(groups.contains("workspace"));
        assert!(groups.contains("local"));
        assert!(groups.contains("stdlib"));

        assert!(dag.mermaid.contains("Workspace & Packages"));
        assert!(dag.mermaid.contains("Local Gift Modules"));
        assert!(dag.mermaid.contains("Gift Standard Library (stdlib)"));

        assert!(dag.edges.iter().any(|(_, _, lbl, _)| lbl == "use (local)"));
        assert!(dag.edges.iter().any(|(_, _, lbl, _)| lbl == "use (stdlib)"));
        assert!(dag
            .edges
            .iter()
            .any(|(_, _, lbl, _)| lbl == "use (workspace)"));
    }

    #[test]
    fn zone_topology_separates_zone_a_b_c_boundaries() {
        let (files, toml) = sample_workspace_files();
        let diagrams = generate_arch_diagrams("flagship_ledger", &files, Some(toml));
        let zone = &diagrams[2];

        assert!(zone
            .nodes
            .iter()
            .any(|(_, lbl, kind, grp)| lbl.contains("VaultEngine")
                && kind == "design"
                && grp == "zone_a_core_m0"));
        assert!(zone
            .nodes
            .iter()
            .any(|(_, lbl, _, grp)| lbl.contains("pure_fee") && grp == "zone_a_core_m0"));
        assert!(zone
            .nodes
            .iter()
            .any(|(_, lbl, _, grp)| lbl.contains("settle_order") && grp == "zone_b_dist_m2"));
        assert!(zone
            .nodes
            .iter()
            .any(|(_, lbl, _, grp)| lbl.contains("bridge_bank_gateway")
                && grp == "zone_c_host_adapter"));
        assert!(zone
            .nodes
            .iter()
            .any(|(_, lbl, kind, grp)| lbl == "HostAdapter<Db>"
                && kind == "host_adapter"
                && grp == "zone_c_host_adapter"));

        assert!(zone.mermaid.contains("Zone A: core_m0 Pure"));
        assert!(zone.mermaid.contains("Zone B: dist_m2 Effectful"));
        assert!(zone.mermaid.contains("Zone C: HostAdapter FFI"));
    }

    #[test]
    fn domain_type_hierarchy_extracts_records_enums_aliases_and_relations() {
        let (files, toml) = sample_workspace_files();
        let diagrams = generate_arch_diagrams("flagship_ledger", &files, Some(toml));
        let hierarchy = &diagrams[3];

        assert!(hierarchy.mermaid.starts_with("classDiagram"));
        assert!(hierarchy.mermaid.contains("<<enum>>"));
        assert!(hierarchy.mermaid.contains("<<record>>"));
        assert!(hierarchy.mermaid.contains("<<alias>>"));
        assert!(hierarchy.mermaid.contains("<<design>>"));
        assert!(hierarchy.dot.contains("shape=record"));
        assert!(hierarchy.plantuml.contains("enum \"OrderStatus\""));
        assert!(hierarchy.plantuml.contains("class \"Order\""));

        // Order -> OrderStatus composition edge
        assert!(hierarchy
            .edges
            .iter()
            .any(|(f, t, _, dashed)| f == "type_Order" && t == "type_OrderStatus" && !*dashed));
        // OrderSnapshot -> Order alias edge
        assert!(hierarchy
            .edges
            .iter()
            .any(|(f, t, lbl, dashed)| f == "type_OrderSnapshot"
                && t == "type_Order"
                && lbl == "alias of"
                && *dashed));
        // VaultEngine -> Order state/event edges
        assert!(hierarchy
            .edges
            .iter()
            .any(|(f, t, _, _)| f == "type_VaultEngine" && t == "type_Order"));
    }

    #[test]
    fn handles_empty_project_and_multiline_record_enum_gracefully() {
        let empty = BTreeMap::new();
        let empty_out = generate_arch_diagrams("", &empty, None);
        assert_eq!(empty_out.len(), 4);
        assert!(empty_out[0]
            .structurizr_dsl
            .as_deref()
            .unwrap_or("")
            .contains("gift_project"));
        assert!(!empty_out[3].nodes.is_empty());

        let mut multiline = BTreeMap::new();
        multiline.insert(
            "src/types.gift".to_string(),
            r#"
module types;

record Account {
    id: Int,
    tier: Tier,
}

enum Tier {
    Retail,
    Institutional(Account),
}
"#
            .to_string(),
        );
        let multi_out = generate_arch_diagrams("multi_demo", &multiline, None);
        let hierarchy = &multi_out[3];
        assert!(hierarchy
            .edges
            .iter()
            .any(|(f, t, _, _)| f == "type_Account" && t == "type_Tier"));
        assert!(hierarchy
            .edges
            .iter()
            .any(|(f, t, _, _)| f == "type_Tier" && t == "type_Account"));
    }
}
