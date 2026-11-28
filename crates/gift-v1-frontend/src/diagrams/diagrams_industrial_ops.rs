// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `diagrams_industrial_ops`: Standalone deterministic Industrial MBSE, Automation,
//! Supply-Chain & Production Operations diagram and standard artifact projector
//! for Pure Unified Gift v1.0.
//!
//! Generates 4 world-standard engineering artifacts in a single deterministic pass
//! using pure Rust 2024 `std` (zero unsafe code, zero hash-randomized maps):
//!
//!   **SysML v2 Textual Model & Block/State Graph** (`sysml_v2_mbse`)
//!
//!   **PLCopen XML (IEC 61131-3 SFC & ST)** (`plcopen_iec61131_sfc`)
//!
//!   **CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph** (`cyclonedx_slsa_sbom`)
//!
//!   **Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology** (`prod_observability_sigterm`)

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use sha2::Digest as _;

/// A single deterministic Industrial MBSE / Automation / Supply-Chain / Ops artifact
/// containing structured graph data, Mermaid, Graphviz DOT, and a domain-standard
/// machine-readable export format (SysML v2, PLCopen XML, CycloneDX 1.5 JSON, or
/// OpenTelemetry/SIGTERM Runbook JSON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndustrialOpsArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    /// `(node_id, label, category_or_stereotype, style_hint)`
    pub nodes: Vec<(String, String, String, String)>,
    /// `(from_id, to_id, edge_label, is_dashed)`
    pub edges: Vec<(String, String, String, bool)>,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_ext: String,
    pub extra_format_body: String,
}

#[derive(Debug, Clone)]
struct ParsedDesign {
    name: String,
    module_name: String,
    states: Vec<(String, String)>,
    events: Vec<ParsedEvent>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedEvent {
    name: String,
    from_state: Option<String>,
    to_state: Option<String>,
    guard: Option<String>,
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    module_name: String,
    zone: &'static str,
    effects: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedModule {
    name: String,
    path: String,
    sha256: String,
    imports: BTreeSet<String>,
    has_secret: bool,
}

#[derive(Debug, Clone)]
struct ParsedManifest {
    package_name: String,
    package_version: String,
    workspace_members: Vec<String>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct ParsedProject {
    project_name: String,
    manifest: ParsedManifest,
    modules: Vec<ParsedModule>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFunction>,
    extern_adapters: BTreeSet<String>,
    all_secrets_present: bool,
}

/// Generates all 4 deterministic Industrial MBSE, Automation, Supply-Chain, and
/// Production Operations artifacts from a map of `(relative_path -> gift_source)`
/// and an optional `gift.toml` manifest string.
pub fn generate_industrial_ops_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
    gift_toml: Option<&str>,
) -> Vec<IndustrialOpsArtifact> {
    let parsed = parse_project(project_name, gift_files, gift_toml);

    vec![
        build_sysml_v2_artifact(&parsed),
        build_plcopen_xml_artifact(&parsed),
        build_cyclonedx_slsa_artifact(&parsed),
        build_observability_sigterm_artifact(&parsed),
    ]
}

// ---------------------------------------------------------------------------
// Deterministic Gift & Manifest Parser (Pure std)
// ---------------------------------------------------------------------------

fn parse_project(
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

// ---------------------------------------------------------------------------
// Artifact 1: SysML v2 Textual Model & Block/State Graph
// ---------------------------------------------------------------------------

fn build_sysml_v2_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let pkg_ident = sanitize_sysml_ident(&project.project_name);
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let root_pkg_id = format!("pkg_{pkg_ident}");
    nodes.insert(
        root_pkg_id.clone(),
        (
            format!("<<package>> {pkg_ident}Model"),
            "package".to_string(),
            "sysml_package".to_string(),
        ),
    );

    let sys_part_id = format!("part_{pkg_ident}_System");
    nodes.insert(
        sys_part_id.clone(),
        (
            format!("<<part def>> {pkg_ident}System"),
            "part_def".to_string(),
            "sysml_part".to_string(),
        ),
    );
    edges.insert((
        root_pkg_id.clone(),
        sys_part_id.clone(),
        "contains".to_string(),
        false,
    ));

    let mut sysml = String::new();
    let _ = writeln!(
        sysml,
        "// OMG SysML v2 Textual Model generated from Pure Unified Gift v1.0"
    );
    let _ = writeln!(sysml, "package {pkg_ident}Model {{");
    let _ = writeln!(sysml, "    private import ScalarValues::*;");
    let _ = writeln!(sysml);

    // Emit requirement defs and constraint defs from design invariants
    let mut req_refs: Vec<String> = Vec::new();
    let mut req_counter: usize = 0;

    if project.designs.is_empty() {
        let default_req = "ReqDeterministicExecution".to_string();
        let default_con = "ConZeroUnsafeBoundary".to_string();
        req_refs.push(default_req.clone());

        let req_id = format!("req_{default_req}");
        let con_id = format!("con_{default_con}");
        nodes.insert(
            req_id.clone(),
            (
                format!("<<requirement def>> {default_req}"),
                "requirement_def".to_string(),
                "sysml_req".to_string(),
            ),
        );
        nodes.insert(
            con_id.clone(),
            (
                format!("<<constraint def>> {default_con}"),
                "constraint_def".to_string(),
                "sysml_constraint".to_string(),
            ),
        );
        edges.insert((
            root_pkg_id.clone(),
            req_id.clone(),
            "owns".to_string(),
            false,
        ));
        edges.insert((req_id.clone(), con_id.clone(), "requires".to_string(), true));
        edges.insert((sys_part_id.clone(), req_id, "satisfy".to_string(), true));

        let _ = writeln!(sysml, "    constraint def {default_con} {{");
        let _ = writeln!(sysml, "        in isDeterministic : Boolean;");
        let _ = writeln!(sysml, "        isDeterministic == true");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
        let _ = writeln!(sysml, "    requirement def {default_req} {{");
        let _ = writeln!(
            sysml,
            "        doc /* All Gift Zone A kernel transitions preserve deterministic state. */"
        );
        let _ = writeln!(sysml, "        attribute verified : Boolean = true;");
        let _ = writeln!(sysml, "        require constraint {{ verified == true }}");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
    }

    for design in &project.designs {
        let d_ident = sanitize_sysml_ident(&design.name);
        let part_id = format!("part_{d_ident}");
        let state_def_id = format!("statedef_{d_ident}States");

        nodes.insert(
            part_id.clone(),
            (
                format!("<<part def>> {d_ident}Controller"),
                "part_def".to_string(),
                "sysml_part".to_string(),
            ),
        );
        nodes.insert(
            state_def_id.clone(),
            (
                format!("<<state def>> {d_ident}States"),
                "state_def".to_string(),
                "sysml_state_def".to_string(),
            ),
        );
        edges.insert((
            sys_part_id.clone(),
            part_id.clone(),
            "composes".to_string(),
            false,
        ));
        edges.insert((
            part_id.clone(),
            state_def_id.clone(),
            "exhibit_state".to_string(),
            false,
        ));

        // Constraint & requirement definitions per invariant
        let invariants: Vec<String> = if design.invariants.is_empty() {
            vec![format!("{d_ident}ConservationInvariant")]
        } else {
            design.invariants.clone()
        };

        let mut design_reqs = Vec::new();
        for inv in &invariants {
            req_counter += 1;
            let req_name = format!("Req_{d_ident}_{req_counter}");
            let con_name = format!("Con_{d_ident}_{req_counter}");
            req_refs.push(req_name.clone());
            design_reqs.push((req_name.clone(), con_name.clone(), inv.clone()));

            let req_id = format!("req_{req_name}");
            let con_id = format!("con_{con_name}");
            nodes.insert(
                req_id.clone(),
                (
                    format!(
                        "<<requirement def>> {req_name}: {}",
                        truncate_label(inv, 40)
                    ),
                    "requirement_def".to_string(),
                    "sysml_req".to_string(),
                ),
            );
            nodes.insert(
                con_id.clone(),
                (
                    format!("<<constraint>> {}", truncate_label(inv, 40)),
                    "constraint".to_string(),
                    "sysml_constraint".to_string(),
                ),
            );
            edges.insert((
                root_pkg_id.clone(),
                req_id.clone(),
                "owns".to_string(),
                false,
            ));
            edges.insert((
                req_id.clone(),
                con_id,
                "require_constraint".to_string(),
                true,
            ));
            edges.insert((part_id.clone(), req_id, "satisfy".to_string(), true));
        }

        for (req_name, con_name, inv_text) in &design_reqs {
            let safe_doc = inv_text.replace("*/", "* /");
            let _ = writeln!(sysml, "    constraint def {con_name} {{");
            let _ = writeln!(sysml, "        doc /* Gift spec: {safe_doc} */");
            let _ = writeln!(sysml, "        in holds : Boolean;");
            let _ = writeln!(sysml, "        holds == true");
            let _ = writeln!(sysml, "    }}");
            let _ = writeln!(sysml);
            let _ = writeln!(sysml, "    requirement def {req_name} {{");
            let _ = writeln!(
                sysml,
                "        doc /* Invariant for design {}: {safe_doc} */",
                design.name
            );
            let _ = writeln!(sysml, "        attribute invariantHolds : Boolean = true;");
            let _ = writeln!(
                sysml,
                "        require constraint c_{req_name} : {con_name} {{ in holds = invariantHolds; }}"
            );
            let _ = writeln!(sysml, "    }}");
            let _ = writeln!(sysml);
        }

        // State definition
        let _ = writeln!(sysml, "    state def {d_ident}States {{");
        let _ = writeln!(sysml, "        entry; then Init;");
        let _ = writeln!(sysml, "        state Init;");

        let init_node = format!("st_{d_ident}_Init");
        nodes.insert(
            init_node.clone(),
            (
                format!("<<state>> {d_ident}::Init"),
                "state".to_string(),
                "sysml_state".to_string(),
            ),
        );
        edges.insert((
            state_def_id.clone(),
            init_node.clone(),
            "entry".to_string(),
            false,
        ));

        let mut state_names: Vec<String> = Vec::new();
        for (sname, _) in &design.states {
            let clean = sanitize_sysml_ident(sname);
            if !state_names.contains(&clean) && clean != "Init" {
                state_names.push(clean.clone());
                let _ = writeln!(sysml, "        state {clean};");
                let st_id = format!("st_{d_ident}_{clean}");
                nodes.insert(
                    st_id.clone(),
                    (
                        format!("<<state>> {d_ident}::{clean}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    ),
                );
                edges.insert((state_def_id.clone(), st_id, "owns_state".to_string(), false));
            }
        }

        if state_names.is_empty() {
            state_names.push("Active".to_string());
            let _ = writeln!(sysml, "        state Active;");
            let st_id = format!("st_{d_ident}_Active");
            nodes.insert(
                st_id.clone(),
                (
                    format!("<<state>> {d_ident}::Active"),
                    "state".to_string(),
                    "sysml_state".to_string(),
                ),
            );
            edges.insert((state_def_id.clone(), st_id, "owns_state".to_string(), false));
        }

        // Transitions
        if design.events.is_empty() {
            let target = &state_names[0];
            let _ = writeln!(
                sysml,
                "        transition InitTo{target} first Init then {target};"
            );
            edges.insert((
                init_node.clone(),
                format!("st_{d_ident}_{target}"),
                "transition".to_string(),
                false,
            ));
        } else {
            for (idx, ev) in design.events.iter().enumerate() {
                let ev_ident = sanitize_sysml_ident(&ev.name);
                let src_st = ev
                    .from_state
                    .as_deref()
                    .map(sanitize_sysml_ident)
                    .unwrap_or_else(|| {
                        if idx == 0 {
                            "Init".to_string()
                        } else {
                            state_names[(idx - 1) % state_names.len()].clone()
                        }
                    });
                let dst_st = ev
                    .to_state
                    .as_deref()
                    .map(sanitize_sysml_ident)
                    .unwrap_or_else(|| state_names[idx % state_names.len()].clone());

                let src_id = format!("st_{d_ident}_{src_st}");
                let dst_id = format!("st_{d_ident}_{dst_st}");
                nodes.entry(src_id.clone()).or_insert_with(|| {
                    (
                        format!("<<state>> {d_ident}::{src_st}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    )
                });
                nodes.entry(dst_id.clone()).or_insert_with(|| {
                    (
                        format!("<<state>> {d_ident}::{dst_st}"),
                        "state".to_string(),
                        "sysml_state".to_string(),
                    )
                });

                let edge_label = match &ev.guard {
                    Some(g) => format!("{ev_ident} [{}]", truncate_label(g, 32)),
                    None => ev_ident.clone(),
                };
                edges.insert((src_id, dst_id, edge_label, false));

                match &ev.guard {
                    Some(g) => {
                        let safe_g = g.replace(';', "");
                        let _ = writeln!(
                            sysml,
                            "        transition T_{ev_ident}_{idx} first {src_st} accept {ev_ident} if ({safe_g}) then {dst_st};"
                        );
                    }
                    None => {
                        let _ = writeln!(
                            sysml,
                            "        transition T_{ev_ident}_{idx} first {src_st} accept {ev_ident} then {dst_st};"
                        );
                    }
                }
            }
        }
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);

        // Part definition for design
        let _ = writeln!(sysml, "    part def {d_ident}Controller {{");
        let _ = writeln!(
            sysml,
            "        doc /* Projected from Gift design {} in module {} */",
            design.name, design.module_name
        );
        for (sname, stype) in &design.states {
            let attr_ident = sanitize_sysml_ident(sname);
            let sysml_ty = map_gift_type_to_sysml(stype);
            let _ = writeln!(sysml, "        attribute {attr_ident} : {sysml_ty};");
        }
        let _ = writeln!(sysml, "        exhibit state lifecycle : {d_ident}States;");
        let _ = writeln!(sysml, "    }}");
        let _ = writeln!(sysml);
    }

    // Module part definitions
    for module in &project.modules {
        let m_ident = sanitize_sysml_ident(&module.name);
        let m_id = format!("part_mod_{m_ident}");
        nodes.insert(
            m_id.clone(),
            (
                format!("<<part def>> Module_{m_ident}"),
                "part_def".to_string(),
                "sysml_module".to_string(),
            ),
        );
        edges.insert((sys_part_id.clone(), m_id, "uses_module".to_string(), false));
        let _ = writeln!(sysml, "    part def Module_{m_ident} {{");
        let _ = writeln!(
            sysml,
            "        attribute sourcePath : String = \"{}\";",
            escape_json(&module.path)
        );
        let _ = writeln!(sysml, "    }}");
    }

    // Root system part def
    let _ = writeln!(sysml);
    let _ = writeln!(sysml, "    part def {pkg_ident}System {{");
    for design in &project.designs {
        let d_ident = sanitize_sysml_ident(&design.name);
        let _ = writeln!(sysml, "        part ctrl_{d_ident} : {d_ident}Controller;");
    }
    for module in &project.modules {
        let m_ident = sanitize_sysml_ident(&module.name);
        let _ = writeln!(sysml, "        part mod_{m_ident} : Module_{m_ident};");
    }
    for req_name in &req_refs {
        let _ = writeln!(sysml, "        satisfy requirement {req_name};");
    }
    let _ = writeln!(sysml, "    }}");
    let _ = writeln!(sysml, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TB", &node_vec, &edge_vec);
    let dot = render_dot("sysml_v2_mbse", "TB", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "sysml_v2_mbse".to_string(),
        title: "SysML v2 Textual Model & Block/State Graph".to_string(),
        purpose: "OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "OMG SysML v2 Textual Notation".to_string(),
        extra_format_ext: "sysml".to_string(),
        extra_format_body: sysml,
    }
}

// ---------------------------------------------------------------------------
// Artifact 2: PLCopen XML (IEC 61131-3 SFC & ST)
// ---------------------------------------------------------------------------

fn build_plcopen_xml_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    let effective_designs: Vec<ParsedDesign> = if project.designs.is_empty() {
        vec![ParsedDesign {
            name: format!(
                "{}MainController",
                sanitize_sysml_ident(&project.project_name)
            ),
            module_name: "main".to_string(),
            states: vec![
                ("Idle".to_string(), "bool".to_string()),
                ("Running".to_string(), "bool".to_string()),
                ("SafeStop".to_string(), "bool".to_string()),
            ],
            events: vec![
                ParsedEvent {
                    name: "StartCmd".to_string(),
                    from_state: Some("Idle".to_string()),
                    to_state: Some("Running".to_string()),
                    guard: Some("interlock_ok && !fault_active".to_string()),
                },
                ParsedEvent {
                    name: "FaultTrip".to_string(),
                    from_state: Some("Running".to_string()),
                    to_state: Some("SafeStop".to_string()),
                    guard: Some("fault_active || temp_c >= 85".to_string()),
                },
            ],
            invariants: vec!["interlock_ok || !running".to_string()],
        }]
    } else {
        project.designs.clone()
    };

    let mut xml = String::new();
    let _ = writeln!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        xml,
        "<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\">"
    );
    let _ = writeln!(
        xml,
        "  <fileHeader companyName=\"Pure Unified Gift\" productName=\"giftc-plcopen\" productVersion=\"1.0\" creationDateTime=\"2026-01-01T00:00:00Z\"/>"
    );
    let _ = writeln!(
        xml,
        "  <contentHeader name=\"{}\" modificationDateTime=\"2026-01-01T00:00:00Z\">",
        escape_xml(&project.project_name)
    );
    let _ = writeln!(xml, "    <coordinateInfo>");
    let _ = writeln!(xml, "      <fbd><scaling x=\"1\" y=\"1\"/></fbd>");
    let _ = writeln!(xml, "      <ld><scaling x=\"1\" y=\"1\"/></ld>");
    let _ = writeln!(xml, "      <sfc><scaling x=\"1\" y=\"1\"/></sfc>");
    let _ = writeln!(xml, "    </coordinateInfo>");
    let _ = writeln!(xml, "  </contentHeader>");
    let _ = writeln!(xml, "  <types>");
    let _ = writeln!(xml, "    <dataTypes/>");
    let _ = writeln!(xml, "    <pous>");

    for design in &effective_designs {
        let fb_name = format!("FB_{}", sanitize_sysml_ident(&design.name));
        let pou_node = format!("pou_{fb_name}");
        nodes.insert(
            pou_node.clone(),
            (
                format!("POU {fb_name} (IEC 61131-3 SFC)"),
                "pou".to_string(),
                "plc_pou".to_string(),
            ),
        );

        let _ = writeln!(
            xml,
            "      <pou name=\"{}\" pouType=\"functionBlock\">",
            escape_xml(&fb_name)
        );
        let _ = writeln!(xml, "        <interface>");
        let _ = writeln!(xml, "          <inputVars>");
        let _ = writeln!(
            xml,
            "            <variable name=\"bEnable\"><type><BOOL/></type></variable>"
        );
        for ev in &design.events {
            let ev_var = format!("bEv_{}", sanitize_sysml_ident(&ev.name));
            let _ = writeln!(
                xml,
                "            <variable name=\"{ev_var}\"><type><BOOL/></type></variable>"
            );
        }
        let _ = writeln!(xml, "          </inputVars>");
        let _ = writeln!(xml, "          <outputVars>");
        let _ = writeln!(
            xml,
            "            <variable name=\"bHealthy\"><type><BOOL/></type></variable>"
        );
        let _ = writeln!(xml, "          </outputVars>");
        let _ = writeln!(xml, "          <localVars>");
        for (sname, stype) in &design.states {
            let vname = sanitize_sysml_ident(sname);
            let iec_ty = map_gift_type_to_iec(stype);
            let _ = writeln!(
                xml,
                "            <variable name=\"{vname}\"><type><{iec_ty}/></type></variable>"
            );
        }
        let _ = writeln!(xml, "          </localVars>");
        let _ = writeln!(xml, "        </interface>");
        let _ = writeln!(xml, "        <body>");
        let _ = writeln!(xml, "          <sfc>");

        // Build step table: localId 1 = INIT, followed by each design state
        let mut step_ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut next_local_id: usize = 1;

        let init_local = next_local_id;
        next_local_id += 1;
        step_ids.insert("INIT".to_string(), init_local);

        let init_graph_id = format!("step_{fb_name}_INIT");
        nodes.insert(
            init_graph_id.clone(),
            (
                format!("[INIT] {fb_name}::INIT"),
                "initial_step".to_string(),
                "sfc_init".to_string(),
            ),
        );
        edges.insert((
            pou_node.clone(),
            init_graph_id.clone(),
            "entry_step".to_string(),
            false,
        ));

        let _ = writeln!(
            xml,
            "            <step localId=\"{init_local}\" name=\"INIT\" initialStep=\"true\">"
        );
        let _ = writeln!(xml, "              <position x=\"100\" y=\"40\"/>");
        let _ = writeln!(
            xml,
            "              <connectionPointOut formalParameter=\"sfc\"/>"
        );
        let _ = writeln!(xml, "            </step>");

        let mut ordered_steps: Vec<String> = Vec::new();
        for (sname, _) in &design.states {
            let clean = sanitize_sysml_ident(sname);
            if !step_ids.contains_key(&clean) {
                let lid = next_local_id;
                next_local_id += 1;
                step_ids.insert(clean.clone(), lid);
                ordered_steps.push(clean.clone());

                let st_graph_id = format!("step_{fb_name}_{clean}");
                nodes.insert(
                    st_graph_id,
                    (
                        format!("[STEP] {fb_name}::{clean}"),
                        "step".to_string(),
                        "sfc_step".to_string(),
                    ),
                );

                let y_pos = 40 + (lid * 80);
                let _ = writeln!(
                    xml,
                    "            <step localId=\"{lid}\" name=\"{clean}\" initialStep=\"false\">"
                );
                let _ = writeln!(xml, "              <position x=\"100\" y=\"{y_pos}\"/>");
                let _ = writeln!(xml, "              <connectionPointIn/>");
                let _ = writeln!(
                    xml,
                    "              <connectionPointOut formalParameter=\"sfc\"/>"
                );
                let _ = writeln!(xml, "            </step>");
            }
        }

        if ordered_steps.is_empty() {
            let lid = next_local_id;
            next_local_id += 1;
            step_ids.insert("ACTIVE".to_string(), lid);
            ordered_steps.push("ACTIVE".to_string());

            let st_graph_id = format!("step_{fb_name}_ACTIVE");
            nodes.insert(
                st_graph_id,
                (
                    format!("[STEP] {fb_name}::ACTIVE"),
                    "step".to_string(),
                    "sfc_step".to_string(),
                ),
            );
            let _ = writeln!(
                xml,
                "            <step localId=\"{lid}\" name=\"ACTIVE\" initialStep=\"false\">"
            );
            let _ = writeln!(xml, "              <position x=\"100\" y=\"120\"/>");
            let _ = writeln!(xml, "              <connectionPointIn/>");
            let _ = writeln!(
                xml,
                "              <connectionPointOut formalParameter=\"sfc\"/>"
            );
            let _ = writeln!(xml, "            </step>");
        }

        // Transitions with ST guards
        let events_to_emit: Vec<ParsedEvent> = if design.events.is_empty() {
            vec![ParsedEvent {
                name: "EnableRun".to_string(),
                from_state: Some("INIT".to_string()),
                to_state: Some(ordered_steps[0].clone()),
                guard: Some("bEnable == true".to_string()),
            }]
        } else {
            design.events.clone()
        };

        for (idx, ev) in events_to_emit.iter().enumerate() {
            let trans_lid = next_local_id;
            next_local_id += 1;

            let src_step = ev
                .from_state
                .as_deref()
                .map(sanitize_sysml_ident)
                .filter(|s| step_ids.contains_key(s))
                .unwrap_or_else(|| {
                    if idx == 0 {
                        "INIT".to_string()
                    } else {
                        ordered_steps[(idx - 1) % ordered_steps.len()].clone()
                    }
                });
            let dst_step = ev
                .to_state
                .as_deref()
                .map(sanitize_sysml_ident)
                .filter(|s| step_ids.contains_key(s))
                .unwrap_or_else(|| ordered_steps[idx % ordered_steps.len()].clone());

            let src_ref_id = *step_ids.get(&src_step).unwrap_or(&init_local);
            let st_guard = match &ev.guard {
                Some(g) => translate_guard_to_st(g),
                None => format!("bEv_{} AND bEnable", sanitize_sysml_ident(&ev.name)),
            };

            let tr_name = format!("T_{}_{}", sanitize_sysml_ident(&ev.name), idx);
            let tr_graph_id = format!("tr_{fb_name}_{tr_name}");
            nodes.insert(
                tr_graph_id.clone(),
                (
                    format!("ST Guard: {}", truncate_label(&st_guard, 36)),
                    "transition".to_string(),
                    "sfc_transition".to_string(),
                ),
            );
            edges.insert((
                format!("step_{fb_name}_{src_step}"),
                tr_graph_id.clone(),
                ev.name.clone(),
                false,
            ));
            edges.insert((
                tr_graph_id,
                format!("step_{fb_name}_{dst_step}"),
                "activates".to_string(),
                false,
            ));

            let y_pos = 80 + (trans_lid * 40);
            let _ = writeln!(xml, "            <transition localId=\"{trans_lid}\">");
            let _ = writeln!(xml, "              <position x=\"100\" y=\"{y_pos}\"/>");
            let _ = writeln!(
                xml,
                "              <connectionPointIn><connection refLocalId=\"{src_ref_id}\"/></connectionPointIn>"
            );
            let _ = writeln!(xml, "              <condition>");
            let _ = writeln!(xml, "                <inline name=\"{tr_name}\">");
            let _ = writeln!(
                xml,
                "                  <ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></ST>",
                escape_xml(&st_guard)
            );
            let _ = writeln!(xml, "                </inline>");
            let _ = writeln!(xml, "              </condition>");
            let _ = writeln!(xml, "            </transition>");
        }

        // Action block for invariant / health supervision in Structured Text
        let act_lid = next_local_id;
        let inv_st = if let Some(first_inv) = design.invariants.first() {
            format!("bHealthy := ({});", translate_guard_to_st(first_inv))
        } else {
            "bHealthy := bEnable;".to_string()
        };
        let _ = writeln!(xml, "            <actionBlock localId=\"{act_lid}\">");
        let _ = writeln!(xml, "              <position x=\"260\" y=\"120\"/>");
        let _ = writeln!(
            xml,
            "              <action localId=\"{}\" qualifier=\"N\">",
            act_lid + 1
        );
        let _ = writeln!(xml, "                <inline>");
        let _ = writeln!(
            xml,
            "                  <ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></ST>",
            escape_xml(&inv_st)
        );
        let _ = writeln!(xml, "                </inline>");
        let _ = writeln!(xml, "              </action>");
        let _ = writeln!(xml, "            </actionBlock>");

        // Cyclic jump back to INIT
        let last_step = ordered_steps
            .last()
            .cloned()
            .unwrap_or_else(|| "INIT".to_string());
        let last_ref_id = *step_ids.get(&last_step).unwrap_or(&init_local);
        let jump_lid = act_lid + 2;
        let _ = writeln!(
            xml,
            "            <jumpStep localId=\"{jump_lid}\" targetName=\"INIT\">"
        );
        let _ = writeln!(
            xml,
            "              <connectionPointIn><connection refLocalId=\"{last_ref_id}\"/></connectionPointIn>"
        );
        let _ = writeln!(xml, "            </jumpStep>");

        edges.insert((
            format!("step_{fb_name}_{last_step}"),
            init_graph_id,
            "cyclic_scan_jump".to_string(),
            true,
        ));

        let _ = writeln!(xml, "          </sfc>");
        let _ = writeln!(xml, "        </body>");
        let _ = writeln!(xml, "      </pou>");
    }

    let _ = writeln!(xml, "    </pous>");
    let _ = writeln!(xml, "  </types>");
    let _ = writeln!(xml, "  <instances>");
    let _ = writeln!(xml, "    <configurations>");
    let _ = writeln!(xml, "      <configuration name=\"GiftPLCConfig\">");
    let _ = writeln!(xml, "        <resource name=\"PrimaryCPU\">");
    let _ = writeln!(
        xml,
        "          <task name=\"CyclicTask_10ms\" priority=\"1\" interval=\"T#10ms\">"
    );
    for design in &effective_designs {
        let fb_name = format!("FB_{}", sanitize_sysml_ident(&design.name));
        let inst_name = format!("INST_{}", sanitize_sysml_ident(&design.name));
        let _ = writeln!(
            xml,
            "            <pouInstance name=\"{inst_name}\" typeName=\"{fb_name}\"/>"
        );
    }
    let _ = writeln!(xml, "          </task>");
    let _ = writeln!(xml, "        </resource>");
    let _ = writeln!(xml, "      </configuration>");
    let _ = writeln!(xml, "    </configurations>");
    let _ = writeln!(xml, "  </instances>");
    let _ = writeln!(xml, "</project>");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TD", &node_vec, &edge_vec);
    let dot = render_dot("plcopen_iec61131_sfc", "TD", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "plcopen_iec61131_sfc".to_string(),
        title: "PLCopen XML (IEC 61131-3 SFC & ST)".to_string(),
        purpose: "Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "PLCopen TC6 XML (IEC 61131-3 SFC & ST)".to_string(),
        extra_format_ext: "xml".to_string(),
        extra_format_body: xml,
    }
}

// ---------------------------------------------------------------------------
// Artifact 3: CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph
// ---------------------------------------------------------------------------

fn build_cyclonedx_slsa_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    // Deterministic root fingerprint over package + all sorted module hashes
    let mut fingerprint_material = String::new();
    let _ = writeln!(
        fingerprint_material,
        "{}@{}",
        project.manifest.package_name, project.manifest.package_version
    );
    for m in &project.modules {
        let _ = writeln!(fingerprint_material, "{}:{}", m.path, m.sha256);
    }
    for (dep, ver) in &project.manifest.dependencies {
        let _ = writeln!(fingerprint_material, "dep:{dep}@{ver}");
    }
    let root_sha256 = sha256_hex(fingerprint_material.as_bytes());
    let serial_uuid = format_deterministic_uuid(&root_sha256);

    let root_ref = format!(
        "pkg:gift/{}@{}",
        sanitize_purl_segment(&project.manifest.package_name),
        sanitize_purl_segment(&project.manifest.package_version)
    );

    let slsa_node = "slsa_provenance".to_string();
    let root_node = format!(
        "app_{}",
        sanitize_sysml_ident(&project.manifest.package_name)
    );

    nodes.insert(
        slsa_node.clone(),
        (
            "SLSA v1.0 Provenance (giftc Reproducible Builder)".to_string(),
            "slsa_attestation".to_string(),
            "sbom_slsa".to_string(),
        ),
    );
    nodes.insert(
        root_node.clone(),
        (
            format!(
                "App {}@{} (SHA-256: {}..)",
                project.manifest.package_name,
                project.manifest.package_version,
                &root_sha256[..12]
            ),
            "application".to_string(),
            "sbom_root".to_string(),
        ),
    );
    edges.insert((
        slsa_node,
        root_node.clone(),
        "attests_build".to_string(),
        true,
    ));

    // Collect components & dependency graph deterministically
    // (bom_ref, component_type, name, version, purl, sha256, scope, zone_tag)
    let mut components: Vec<(String, &str, String, String, String, String, &str, &str)> =
        Vec::new();
    let mut dep_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    dep_map.insert(root_ref.clone(), BTreeSet::new());

    for member in &project.manifest.workspace_members {
        let mem_sha = sha256_hex(format!("workspace:{member}").as_bytes());
        let mem_ref = format!(
            "pkg:gift/{}@{}",
            sanitize_purl_segment(member),
            sanitize_purl_segment(&project.manifest.package_version)
        );
        components.push((
            mem_ref.clone(),
            "library",
            member.clone(),
            project.manifest.package_version.clone(),
            mem_ref.clone(),
            mem_sha,
            "required",
            "WorkspaceMember",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(mem_ref);
        }

        let mid = format!("ws_{}", sanitize_sysml_ident(member));
        nodes.insert(
            mid.clone(),
            (
                format!("Workspace Member: {member}"),
                "workspace".to_string(),
                "sbom_workspace".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            mid,
            "workspace_member".to_string(),
            false,
        ));
    }

    for (dep_name, dep_ver) in &project.manifest.dependencies {
        let dep_sha = sha256_hex(format!("dependency:{dep_name}@{dep_ver}").as_bytes());
        let dep_ref = format!(
            "pkg:gift/{}@{}",
            sanitize_purl_segment(dep_name),
            sanitize_purl_segment(dep_ver)
        );
        components.push((
            dep_ref.clone(),
            "library",
            dep_name.clone(),
            dep_ver.clone(),
            dep_ref.clone(),
            dep_sha,
            "required",
            "ExternalDependency",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(dep_ref);
        }

        let did = format!("dep_{}", sanitize_sysml_ident(dep_name));
        nodes.insert(
            did.clone(),
            (
                format!("Dep {dep_name}@{dep_ver}"),
                "dependency".to_string(),
                "sbom_dep".to_string(),
            ),
        );
        edges.insert((root_node.clone(), did, "depends_on".to_string(), false));
    }

    let mut std_imports_seen: BTreeSet<String> = BTreeSet::new();
    for module in &project.modules {
        let mod_ref = format!(
            "pkg:gift/{}/{}@{}",
            sanitize_purl_segment(&project.manifest.package_name),
            sanitize_purl_segment(&module.name),
            sanitize_purl_segment(&project.manifest.package_version)
        );
        components.push((
            mod_ref.clone(),
            "file",
            module.path.clone(),
            project.manifest.package_version.clone(),
            mod_ref.clone(),
            module.sha256.clone(),
            "required",
            "GiftModule",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(mod_ref.clone());
        }

        let mod_node = format!("mod_{}", sanitize_sysml_ident(&module.name));
        nodes.insert(
            mod_node.clone(),
            (
                format!("Module {} ({}..)", module.name, &module.sha256[..8]),
                "module".to_string(),
                "sbom_module".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            mod_node.clone(),
            "contains".to_string(),
            false,
        ));

        let mod_deps = dep_map.entry(mod_ref).or_default();
        for imp in &module.imports {
            if imp.starts_with("std.") {
                std_imports_seen.insert(imp.clone());
                let std_ref = format!("pkg:gift/{}@1.0.0", sanitize_purl_segment(imp));
                mod_deps.insert(std_ref);
                let std_node = format!("std_{}", sanitize_sysml_ident(imp));
                nodes.insert(
                    std_node.clone(),
                    (
                        format!("Sysroot {imp}@1.0.0"),
                        "stdlib".to_string(),
                        "sbom_std".to_string(),
                    ),
                );
                edges.insert((mod_node.clone(), std_node, "imports".to_string(), false));
            }
        }
    }

    for std_imp in &std_imports_seen {
        let std_sha = sha256_hex(format!("sysroot:{std_imp}@1.0.0").as_bytes());
        let std_ref = format!("pkg:gift/{}@1.0.0", sanitize_purl_segment(std_imp));
        components.push((
            std_ref.clone(),
            "library",
            std_imp.clone(),
            "1.0.0".to_string(),
            std_ref,
            std_sha,
            "required",
            "OfflineSysroot",
        ));
    }

    for adapter in &project.extern_adapters {
        let ad_sha = sha256_hex(format!("zone_c:{adapter}").as_bytes());
        let ad_ref = format!(
            "pkg:generic/zone-c-{}@1.0.0",
            sanitize_purl_segment(adapter)
        );
        components.push((
            ad_ref.clone(),
            "library",
            adapter.clone(),
            "1.0.0".to_string(),
            ad_ref.clone(),
            ad_sha,
            "required",
            "ZoneC_HostAdapter",
        ));
        if let Some(root_deps) = dep_map.get_mut(&root_ref) {
            root_deps.insert(ad_ref);
        }

        let aid = format!("ffi_{}", sanitize_sysml_ident(adapter));
        nodes.insert(
            aid.clone(),
            (
                format!("Zone C FFI: {adapter}"),
                "ffi_boundary".to_string(),
                "sbom_zone_c".to_string(),
            ),
        );
        edges.insert((
            root_node.clone(),
            aid,
            "zone_c_host_adapter".to_string(),
            true,
        ));
    }

    // Render strict CycloneDX 1.5 JSON
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"bomFormat\": \"CycloneDX\",");
    let _ = writeln!(json, "  \"specVersion\": \"1.5\",");
    let _ = writeln!(json, "  \"serialNumber\": \"urn:uuid:{serial_uuid}\",");
    let _ = writeln!(json, "  \"version\": 1,");
    let _ = writeln!(json, "  \"metadata\": {{");
    let _ = writeln!(json, "    \"timestamp\": \"2026-01-01T00:00:00Z\",");
    let _ = writeln!(json, "    \"tools\": {{");
    let _ = writeln!(json, "      \"components\": [");
    let _ = writeln!(json, "        {{");
    let _ = writeln!(json, "          \"type\": \"application\",");
    let _ = writeln!(json, "          \"name\": \"giftc\",");
    let _ = writeln!(json, "          \"version\": \"1.0.0\"");
    let _ = writeln!(json, "        }}");
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }},");
    let _ = writeln!(json, "    \"component\": {{");
    let _ = writeln!(json, "      \"bom-ref\": \"{}\",", escape_json(&root_ref));
    let _ = writeln!(json, "      \"type\": \"application\",");
    let _ = writeln!(
        json,
        "      \"name\": \"{}\",",
        escape_json(&project.manifest.package_name)
    );
    let _ = writeln!(
        json,
        "      \"version\": \"{}\",",
        escape_json(&project.manifest.package_version)
    );
    let _ = writeln!(json, "      \"purl\": \"{}\",", escape_json(&root_ref));
    let _ = writeln!(json, "      \"hashes\": [");
    let _ = writeln!(
        json,
        "        {{ \"alg\": \"SHA-256\", \"content\": \"{root_sha256}\" }}"
    );
    let _ = writeln!(json, "      ],");
    let _ = writeln!(json, "      \"properties\": [");
    let _ = writeln!(
        json,
        "        {{ \"name\": \"slsa:buildType\", \"value\": \"https://gift-lang.org/slsa/reproducible-build/v1\" }},"
    );
    let _ = writeln!(
        json,
        "        {{ \"name\": \"slsa:builder.id\", \"value\": \"https://gift-lang.org/builders/giftc-v1\" }},"
    );
    let _ = writeln!(
        json,
        "        {{ \"name\": \"gift:reproducible\", \"value\": \"true\" }}"
    );
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  }},");

    // Components array
    let _ = writeln!(json, "  \"components\": [");
    for (idx, (bref, ctype, cname, cver, purl, csha, scope, ztag)) in components.iter().enumerate()
    {
        let comma = if idx + 1 < components.len() { "," } else { "" };
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"bom-ref\": \"{}\",", escape_json(bref));
        let _ = writeln!(json, "      \"type\": \"{ctype}\",");
        let _ = writeln!(json, "      \"name\": \"{}\",", escape_json(cname));
        let _ = writeln!(json, "      \"version\": \"{}\",", escape_json(cver));
        let _ = writeln!(json, "      \"scope\": \"{scope}\",");
        let _ = writeln!(json, "      \"purl\": \"{}\",", escape_json(purl));
        let _ = writeln!(json, "      \"hashes\": [");
        let _ = writeln!(
            json,
            "        {{ \"alg\": \"SHA-256\", \"content\": \"{csha}\" }}"
        );
        let _ = writeln!(json, "      ],");
        let _ = writeln!(json, "      \"properties\": [");
        let _ = writeln!(
            json,
            "        {{ \"name\": \"gift:classification\", \"value\": \"{ztag}\" }}"
        );
        let _ = writeln!(json, "      ]");
        let _ = writeln!(json, "    }}{comma}");
    }
    let _ = writeln!(json, "  ],");

    // Dependencies array
    let _ = writeln!(json, "  \"dependencies\": [");
    let dep_entries: Vec<(&String, &BTreeSet<String>)> = dep_map.iter().collect();
    for (idx, (src_ref, targets)) in dep_entries.iter().enumerate() {
        let comma = if idx + 1 < dep_entries.len() { "," } else { "" };
        let _ = writeln!(json, "    {{");
        let _ = writeln!(json, "      \"ref\": \"{}\",", escape_json(src_ref));
        let _ = write!(json, "      \"dependsOn\": [");
        for (tidx, tgt) in targets.iter().enumerate() {
            if tidx > 0 {
                let _ = write!(json, ", ");
            }
            let _ = write!(json, "\"{}\"", escape_json(tgt));
        }
        let _ = writeln!(json, "]");
        let _ = writeln!(json, "    }}{comma}");
    }
    let _ = writeln!(json, "  ],");

    // Formulation (SLSA v1.0 Provenance)
    let _ = writeln!(json, "  \"formulation\": [");
    let _ = writeln!(json, "    {{");
    let _ = writeln!(json, "      \"bom-ref\": \"slsa-v1-provenance\",");
    let _ = writeln!(json, "      \"workflows\": [");
    let _ = writeln!(json, "        {{");
    let _ = writeln!(
        json,
        "          \"bom-ref\": \"giftc-deterministic-pipeline\","
    );
    let _ = writeln!(
        json,
        "          \"uid\": \"slsa-provenance-{}\",",
        &root_sha256[..16]
    );
    let _ = writeln!(
        json,
        "          \"name\": \"Pure Unified Gift Reproducible Build\","
    );
    let _ = writeln!(json, "          \"taskTypes\": [\"build\", \"verify\"]");
    let _ = writeln!(json, "        }}");
    let _ = writeln!(json, "      ]");
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("LR", &node_vec, &edge_vec);
    let dot = render_dot("cyclonedx_slsa_sbom", "LR", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "cyclonedx_slsa_sbom".to_string(),
        title: "CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph".to_string(),
        purpose: "Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "CycloneDX 1.5 SBOM + SLSA v1.0 Provenance JSON".to_string(),
        extra_format_ext: "cdx.json".to_string(),
        extra_format_body: json,
    }
}

// ---------------------------------------------------------------------------
// Artifact 4: Production Observability, W3C TraceContext & SIGTERM Drain
// ---------------------------------------------------------------------------

fn build_observability_sigterm_artifact(project: &ParsedProject) -> IndustrialOpsArtifact {
    let mut nodes: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    let mut edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    // W3C TraceContext & Telemetry Pipeline Nodes
    nodes.insert(
        "ingress_w3c".to_string(),
        (
            "Ingress Gateway (W3C traceparent / tracestate)".to_string(),
            "ingress".to_string(),
            "obs_ingress".to_string(),
        ),
    );
    nodes.insert(
        "zone_b_runtime".to_string(),
        (
            "Zone B dist_m2 Runtime (CPS Span Propagation)".to_string(),
            "runtime_zone_b".to_string(),
            "obs_zone_b".to_string(),
        ),
    );
    nodes.insert(
        "zone_a_kernel".to_string(),
        (
            "Zone A core_m0 Pure Kernel (Zero-Alloc Deterministic Step)".to_string(),
            "runtime_zone_a".to_string(),
            "obs_zone_a".to_string(),
        ),
    );
    nodes.insert(
        "zone_c_adapter".to_string(),
        (
            "Zone C HostAdapter FFI (Panic-Contained & Taint Guarded)".to_string(),
            "runtime_zone_c".to_string(),
            "obs_zone_c".to_string(),
        ),
    );
    nodes.insert(
        "otel_collector".to_string(),
        (
            "OTLP Collector (Traces + Metrics + Redacted Logs)".to_string(),
            "telemetry".to_string(),
            "obs_otel".to_string(),
        ),
    );

    edges.insert((
        "ingress_w3c".to_string(),
        "zone_b_runtime".to_string(),
        "traceparent_extract".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "zone_a_kernel".to_string(),
        "deterministic_step_span".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "zone_c_adapter".to_string(),
        "traceparent_inject".to_string(),
        false,
    ));
    edges.insert((
        "zone_b_runtime".to_string(),
        "otel_collector".to_string(),
        "otlp_spans_logs".to_string(),
        true,
    ));
    edges.insert((
        "zone_a_kernel".to_string(),
        "otel_collector".to_string(),
        "step_metrics_counters".to_string(),
        true,
    ));
    edges.insert((
        "zone_c_adapter".to_string(),
        "otel_collector".to_string(),
        "ffi_error_spans".to_string(),
        true,
    ));

    // Map discovered designs & effectful functions into observability spans
    let mut span_names: Vec<(String, &str)> = Vec::new();
    for design in &project.designs {
        let did = format!("span_design_{}", sanitize_sysml_ident(&design.name));
        let sname = format!("gift.design.{}", design.name);
        span_names.push((sname, "ZoneA"));
        nodes.insert(
            did.clone(),
            (
                format!("Span: design {}", design.name),
                "design_span".to_string(),
                "obs_span".to_string(),
            ),
        );
        edges.insert((
            "zone_a_kernel".to_string(),
            did.clone(),
            "executes".to_string(),
            false,
        ));
        edges.insert((
            did,
            "otel_collector".to_string(),
            "transition_counter".to_string(),
            true,
        ));
    }

    for func in &project.functions {
        let fid = format!(
            "span_fn_{}_{}",
            sanitize_sysml_ident(&func.module_name),
            sanitize_sysml_ident(&func.name)
        );
        let sname = format!("gift.fn.{}.{}", func.module_name, func.name);
        span_names.push((sname, func.zone));
        let parent_zone = match func.zone {
            "ZoneC" => "zone_c_adapter",
            "ZoneB" => "zone_b_runtime",
            _ => "zone_a_kernel",
        };
        let eff_suffix = if func.effects.is_empty() {
            String::new()
        } else {
            format!(" [{}]", func.effects.join(", "))
        };
        nodes.insert(
            fid.clone(),
            (
                format!("Span: {}::{}{}", func.module_name, func.name, eff_suffix),
                "function_span".to_string(),
                "obs_span".to_string(),
            ),
        );
        edges.insert((
            parent_zone.to_string(),
            fid,
            "instruments".to_string(),
            false,
        ));
    }

    // SIGTERM Graceful-Drain Lifecycle Topology
    let drain_stages = [
        (
            "sigterm_running",
            "RUNNING (Healthy / Ready 200)",
            "drain_state",
        ),
        (
            "sigterm_received",
            "SIGTERM_RECEIVED (Signal Trap)",
            "drain_signal",
        ),
        (
            "sigterm_readiness_503",
            "READINESS_FAIL_503 (Stop New Ingress)",
            "drain_gate",
        ),
        (
            "sigterm_drain_leases",
            "DRAIN_INFLIGHT_LEASES (OneShotLease & CPS)",
            "drain_active",
        ),
        (
            "sigterm_flush_otlp",
            "FLUSH_TELEMETRY_OTLP (ForceFlush Spans)",
            "drain_flush",
        ),
        (
            "sigterm_checkpoint",
            "CHECKPOINT_LEDGER (Fsync Durable State)",
            "drain_checkpoint",
        ),
        ("sigterm_exit_0", "EXIT_0 (Clean Shutdown)", "drain_exit_ok"),
        (
            "sigterm_abort_143",
            "FORCE_ABORT_143 (Drain Deadline Exceeded)",
            "drain_exit_timeout",
        ),
    ];

    for (id, label, cat) in drain_stages {
        nodes.insert(
            id.to_string(),
            (label.to_string(), cat.to_string(), "obs_drain".to_string()),
        );
    }

    edges.insert((
        "sigterm_running".to_string(),
        "sigterm_received".to_string(),
        "SIGTERM / SIGINT".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_received".to_string(),
        "sigterm_readiness_503".to_string(),
        "t=0ms flip_readiness".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_readiness_503".to_string(),
        "ingress_w3c".to_string(),
        "stop_accepting_traffic".to_string(),
        true,
    ));
    edges.insert((
        "sigterm_readiness_503".to_string(),
        "sigterm_drain_leases".to_string(),
        "wait_inflight_zero".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_drain_leases".to_string(),
        "sigterm_flush_otlp".to_string(),
        "all_leases_released".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_flush_otlp".to_string(),
        "otel_collector".to_string(),
        "otlp_force_flush".to_string(),
        true,
    ));
    edges.insert((
        "sigterm_flush_otlp".to_string(),
        "sigterm_checkpoint".to_string(),
        "telemetry_flushed".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_checkpoint".to_string(),
        "sigterm_exit_0".to_string(),
        "ledger_fsynced".to_string(),
        false,
    ));
    edges.insert((
        "sigterm_drain_leases".to_string(),
        "sigterm_abort_143".to_string(),
        "deadline_30s_exceeded".to_string(),
        true,
    ));

    // Secret/PII redaction flag
    let secret_modules: Vec<String> = project
        .modules
        .iter()
        .filter(|m| m.has_secret)
        .map(|m| m.name.clone())
        .collect();

    // Render OpenTelemetry & SIGTERM Graceful-Drain JSON Runbook
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"schema\": \"gift.ops.observability.v1\",");
    let _ = writeln!(
        json,
        "  \"serviceName\": \"{}\",",
        escape_json(&project.manifest.package_name)
    );
    let _ = writeln!(
        json,
        "  \"serviceVersion\": \"{}\",",
        escape_json(&project.manifest.package_version)
    );
    let _ = writeln!(json, "  \"w3cTraceContext\": {{");
    let _ = writeln!(
        json,
        "    \"propagators\": [\"traceparent\", \"tracestate\", \"baggage\"],"
    );
    let _ = writeln!(json, "    \"version\": \"00\",");
    let _ = writeln!(json, "    \"zonePropagation\": {{");
    let _ = writeln!(json, "      \"ZoneA\": \"read_only_correlation_id\",");
    let _ = writeln!(json, "      \"ZoneB\": \"full_cps_span_context\",");
    let _ = writeln!(
        json,
        "      \"ZoneC\": \"explicit_host_adapter_header_injection\""
    );
    let _ = writeln!(json, "    }}");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"piiAndSecretRedaction\": {{");
    let _ = writeln!(
        json,
        "    \"secretsDetectedInSource\": {},",
        if project.all_secrets_present {
            "true"
        } else {
            "false"
        }
    );
    let _ = writeln!(json, "    \"enforced\": true,");
    let _ = write!(json, "    \"redactedModules\": [");
    for (idx, mname) in secret_modules.iter().enumerate() {
        if idx > 0 {
            let _ = write!(json, ", ");
        }
        let _ = write!(json, "\"{}\"", escape_json(mname));
    }
    let _ = writeln!(json, "]");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"telemetrySignals\": {{");
    let _ = writeln!(json, "    \"otlpProtocol\": \"grpc/http2\",");
    let _ = writeln!(json, "    \"metrics\": [");
    let _ = writeln!(json, "      \"gift_design_transitions_total\",");
    let _ = writeln!(json, "      \"gift_zone_a_step_duration_us\",");
    let _ = writeln!(json, "      \"gift_zone_c_ffi_errors_total\",");
    let _ = writeln!(json, "      \"gift_inflight_leases_active\",");
    let _ = writeln!(json, "      \"gift_sigterm_drain_duration_ms\"");
    let _ = writeln!(json, "    ],");
    let _ = writeln!(json, "    \"instrumentedSpans\": [");
    for (idx, (sname, zone)) in span_names.iter().enumerate() {
        let comma = if idx + 1 < span_names.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "      {{ \"span\": \"{}\", \"zone\": \"{zone}\" }}{comma}",
            escape_json(sname)
        );
    }
    let _ = writeln!(json, "    ]");
    let _ = writeln!(json, "  }},");
    let _ = writeln!(json, "  \"sigtermGracefulDrain\": {{");
    let _ = writeln!(json, "    \"signals\": [\"SIGTERM\", \"SIGINT\"],");
    let _ = writeln!(json, "    \"drainDeadlineMs\": 30000,");
    let _ = writeln!(json, "    \"otlpFlushTimeoutMs\": 5000,");
    let _ = writeln!(json, "    \"sequence\": [");
    let _ = writeln!(json, "      \"RUNNING\",");
    let _ = writeln!(json, "      \"SIGTERM_RECEIVED\",");
    let _ = writeln!(json, "      \"READINESS_FAIL_503\",");
    let _ = writeln!(json, "      \"DRAIN_INFLIGHT_LEASES\",");
    let _ = writeln!(json, "      \"FLUSH_TELEMETRY_OTLP\",");
    let _ = writeln!(json, "      \"CHECKPOINT_LEDGER\",");
    let _ = writeln!(json, "      \"EXIT_0\"");
    let _ = writeln!(json, "    ],");
    let _ = writeln!(json, "    \"timeoutFallback\": \"FORCE_ABORT_143\"");
    let _ = writeln!(json, "  }}");
    let _ = writeln!(json, "}}");

    let node_vec = map_to_node_vec(&nodes);
    let edge_vec: Vec<(String, String, String, bool)> = edges.into_iter().collect();
    let mermaid = render_mermaid("TB", &node_vec, &edge_vec);
    let dot = render_dot("prod_observability_sigterm", "TB", &node_vec, &edge_vec);

    IndustrialOpsArtifact {
        id: "prod_observability_sigterm".to_string(),
        title: "Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology".to_string(),
        purpose: "End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology.".to_string(),
        nodes: node_vec,
        edges: edge_vec,
        mermaid,
        dot,
        extra_format_name: "OpenTelemetry & SIGTERM Graceful-Drain Runbook JSON".to_string(),
        extra_format_ext: "obs.json".to_string(),
        extra_format_body: json,
    }
}

// ---------------------------------------------------------------------------
// Deterministic Graph Renderers (Mermaid & Graphviz DOT)
// ---------------------------------------------------------------------------

fn map_to_node_vec(
    nodes: &BTreeMap<String, (String, String, String)>,
) -> Vec<(String, String, String, String)> {
    nodes
        .iter()
        .map(|(id, (label, cat, style))| (id.clone(), label.clone(), cat.clone(), style.clone()))
        .collect()
}

fn render_mermaid(
    direction: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "flowchart {direction}");
    for (id, label, cat, _style) in nodes {
        let escaped = escape_mermaid(label);
        match cat.as_str() {
            "requirement_def" | "constraint_def" | "constraint" => {
                let _ = writeln!(out, "    {id}{{\"{escaped}\"}}");
            }
            "state" | "initial_step" | "step" | "drain_state" | "drain_exit_ok" => {
                let _ = writeln!(out, "    {id}([\"{escaped}\"])");
            }
            "telemetry" | "slsa_attestation" => {
                let _ = writeln!(out, "    {id}[(\"{escaped}\")]");
            }
            _ => {
                let _ = writeln!(out, "    {id}[\"{escaped}\"]");
            }
        }
    }
    for (from, to, label, is_dashed) in edges {
        let escaped = escape_mermaid(label);
        if *is_dashed {
            let _ = writeln!(out, "    {from} -. \"{escaped}\" .-> {to}");
        } else {
            let _ = writeln!(out, "    {from} -- \"{escaped}\" --> {to}");
        }
    }
    out
}

fn render_dot(
    graph_name: &str,
    rankdir: &str,
    nodes: &[(String, String, String, String)],
    edges: &[(String, String, String, bool)],
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "digraph {graph_name} {{");
    let _ = writeln!(out, "  rankdir={rankdir};");
    let _ = writeln!(out, "  node [fontname=\"Helvetica\", fontsize=10];");
    let _ = writeln!(out, "  edge [fontname=\"Helvetica\", fontsize=9];");
    for (id, label, cat, _style) in nodes {
        let shape = match cat.as_str() {
            "requirement_def" | "constraint_def" | "constraint" => "note",
            "state" | "initial_step" | "step" | "drain_state" => "Mrecord",
            "transition" | "drain_signal" => "diamond",
            "telemetry" | "slsa_attestation" => "cylinder",
            _ => "box",
        };
        let _ = writeln!(
            out,
            "  {id} [label=\"{}\", shape={shape}];",
            escape_dot(label)
        );
    }
    for (from, to, label, is_dashed) in edges {
        let style = if *is_dashed { "dashed" } else { "solid" };
        let _ = writeln!(
            out,
            "  {from} -> {to} [label=\"{}\", style={style}];",
            escape_dot(label)
        );
    }
    let _ = writeln!(out, "}}");
    out
}

// ---------------------------------------------------------------------------
// Language & Format Helpers
// ---------------------------------------------------------------------------

fn sanitize_sysml_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "Item".to_string()
    } else if trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        format!("N_{trimmed}")
    } else {
        trimmed
    }
}

fn sanitize_purl_segment(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    }
}

fn map_gift_type_to_sysml(gift_ty: &str) -> &'static str {
    let t = gift_ty.trim();
    if t.starts_with("bool") || t == "Bool" {
        "Boolean"
    } else if t.starts_with('f') || t.contains("Decimal") || t.contains("Real") {
        "Real"
    } else if t.contains("Str") || t.contains("String") {
        "String"
    } else {
        "Integer"
    }
}

fn map_gift_type_to_iec(gift_ty: &str) -> &'static str {
    let t = gift_ty.trim();
    if t.starts_with("bool") || t == "Bool" {
        "BOOL"
    } else if t == "i64" || t == "u64" {
        "LINT"
    } else if t.starts_with('f') || t.contains("Decimal") || t.contains("Real") {
        "LREAL"
    } else if t.contains("Str") || t.contains("String") {
        "STRING"
    } else {
        "DINT"
    }
}

fn translate_guard_to_st(guard: &str) -> String {
    // Converts Gift boolean/comparison operators to IEC 61131-3 Structured Text
    let mut st = guard.trim().to_string();
    st = st.replace("&&", " AND ");
    st = st.replace("||", " OR ");
    st = st.replace("!=", " <> ");
    st = st.replace("==", " = ");
    // Convert unary `!ident` to `NOT ident` while avoiding `<>`
    let mut result = String::with_capacity(st.len() + 8);
    let chars: Vec<char> = st.chars().collect();
    let mut idx = 0;
    while idx < chars.len() {
        if chars[idx] == '!' {
            result.push_str("NOT ");
        } else {
            result.push(chars[idx]);
        }
        idx += 1;
    }
    // Collapse redundant spaces deterministically
    result.split_whitespace().collect::<Vec<&str>>().join(" ")
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_json(s: &str) -> String {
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

fn escape_mermaid(s: &str) -> String {
    s.replace('"', "'").replace('\n', " ")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

// ---------------------------------------------------------------------------
// Pure-std FIPS 180-4 SHA-256 & Deterministic UUID Formatting
// ---------------------------------------------------------------------------

fn sha256_hex(input: &[u8]) -> String {
    let digest = sha2::Sha256::digest(input);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

fn format_deterministic_uuid(sha_hex: &str) -> String {
    // Format first 32 hex chars as an RFC 4122 v5-shaped UUID
    let h = if sha_hex.len() >= 32 {
        sha_hex
    } else {
        "00000000000000000000000000000000"
    };
    format!(
        "{}-{}-5{}-8{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

// ---------------------------------------------------------------------------
// Comprehensive Verification Test Suite
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_gift_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/turbine_ctrl.gift".to_string(),
            r#"
module turbine_ctrl;
use std.io;
use std.time;

design TurbineSafety {
    state Idle: bool;
    state Running: bool;
    state EmergencyStop: bool;
    state pressure_bar: i64;
    on StartTurbine when pressure_bar >= 10 && !EmergencyStop -> Running;
    on TripOverspeed when pressure_bar > 120 || EmergencyStop -> EmergencyStop;
    spec pressure_bar <= 150;
}

fn compute_setpoint(pressure: i64) -> i64 {
    pressure
}

pub fn telemetry_dispatch(token: Secret<String>) with IO, Clock -> bool {
    true
}

extern host_plc_driver;
"#
            .to_string(),
        );
        files
    }

    fn sample_gift_toml() -> &'static str {
        r#"
[package]
name = "turbine-safety-ops"
version = "1.2.0"

[workspace]
members = ["crates/turbine-core", "crates/turbine-io"]

[dependencies]
gift-numerics = "1.0.0"
gift-telemetry = { version = "0.9.4" }
"#
    }

    fn has_balanced_delimiters(s: &str, open: char, close: char) -> bool {
        let mut depth: i32 = 0;
        let mut in_string = false;
        let mut prev_escape = false;
        for ch in s.chars() {
            if in_string {
                if prev_escape {
                    prev_escape = false;
                } else if ch == '\\' {
                    prev_escape = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            if ch == '"' {
                in_string = true;
                continue;
            }
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
        }
        depth == 0 && !in_string
    }

    #[test]
    fn generates_all_four_artifacts_deterministically() {
        let files = sample_gift_files();
        let toml = Some(sample_gift_toml());

        let first = generate_industrial_ops_diagrams("TurbineOps", &files, toml);
        let second = generate_industrial_ops_diagrams("TurbineOps", &files, toml);

        assert_eq!(first.len(), 4);
        assert_eq!(first, second);
        assert_eq!(first[0].id, "sysml_v2_mbse");
        assert_eq!(first[1].id, "plcopen_iec61131_sfc");
        assert_eq!(first[2].id, "cyclonedx_slsa_sbom");
        assert_eq!(first[3].id, "prod_observability_sigterm");

        for artifact in &first {
            assert!(!artifact.title.is_empty());
            assert!(!artifact.purpose.is_empty());
            assert!(!artifact.nodes.is_empty());
            assert!(!artifact.edges.is_empty());
            assert!(artifact.mermaid.starts_with("flowchart "));
            assert!(artifact.dot.starts_with("digraph "));
            assert!(artifact.dot.trim_end().ends_with('}'));
            assert!(!artifact.extra_format_name.is_empty());
            assert!(!artifact.extra_format_ext.is_empty());
            assert!(!artifact.extra_format_body.is_empty());
        }
    }

    #[test]
    fn sysml_v2_artifact_contains_valid_omg_constructs() {
        let files = sample_gift_files();
        let artifacts =
            generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
        let sysml = &artifacts[0];

        assert_eq!(sysml.extra_format_ext, "sysml");
        let body = &sysml.extra_format_body;
        assert!(body.contains("package TurbineOpsModel {"));
        assert!(body.contains("private import ScalarValues::*;"));
        assert!(body.contains("part def TurbineSafetyController {"));
        assert!(body.contains("state def TurbineSafetyStates {"));
        assert!(body.contains("requirement def Req_TurbineSafety_1 {"));
        assert!(body.contains("constraint def Con_TurbineSafety_1 {"));
        assert!(body.contains("require constraint "));
        assert!(body.contains("transition T_StartTurbine_0"));
        assert!(body.contains("satisfy requirement Req_TurbineSafety_1;"));
        assert!(has_balanced_delimiters(body, '{', '}'));
    }

    #[test]
    fn plcopen_xml_artifact_contains_valid_iec61131_sfc_and_st() {
        let files = sample_gift_files();
        let artifacts =
            generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
        let plc = &artifacts[1];

        assert_eq!(plc.extra_format_ext, "xml");
        let xml = &plc.extra_format_body;
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\">"));
        assert!(xml.contains("</project>"));
        assert!(xml.contains("<sfc>"));
        assert!(xml.contains("</sfc>"));
        assert!(xml.contains("<step localId=\"1\" name=\"INIT\" initialStep=\"true\">"));
        assert!(xml.contains("</step>"));
        assert!(xml.contains("<transition localId="));
        assert!(xml.contains("</transition>"));
        assert!(xml.contains("<ST><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">"));
        // Verify Gift guard operators were translated to IEC 61131-3 ST and XML-escaped
        assert!(xml.contains("pressure_bar &gt;= 10 AND NOT EmergencyStop"));
        assert!(xml.contains("pressure_bar &gt; 120 OR EmergencyStop"));
        assert!(xml.contains("FB_TurbineSafety"));
    }

    #[test]
    fn cyclonedx_sbom_is_valid_1_5_json_with_real_sha256_and_slsa() {
        // Verify FIPS 180-4 SHA-256 against canonical empty-string vector
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let files = sample_gift_files();
        let artifacts =
            generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
        let sbom = &artifacts[2];

        assert_eq!(sbom.extra_format_ext, "cdx.json");
        let body = &sbom.extra_format_body;
        assert!(body.contains("\"bomFormat\": \"CycloneDX\""));
        assert!(body.contains("\"specVersion\": \"1.5\""));
        assert!(body.contains("\"serialNumber\": \"urn:uuid:"));
        assert!(body.contains("\"name\": \"turbine-safety-ops\""));
        assert!(body.contains("\"version\": \"1.2.0\""));
        assert!(body.contains("\"name\": \"gift-numerics\""));
        assert!(body.contains("\"name\": \"gift-telemetry\""));
        assert!(body.contains("\"alg\": \"SHA-256\""));
        assert!(body.contains("slsa:buildType"));
        assert!(body.contains("\"formulation\": ["));
        assert!(body.contains("host_plc_driver"));
        assert!(has_balanced_delimiters(body, '{', '}'));
        assert!(has_balanced_delimiters(body, '[', ']'));
    }

    #[test]
    fn observability_sigterm_artifact_covers_w3c_and_graceful_drain() {
        let files = sample_gift_files();
        let artifacts =
            generate_industrial_ops_diagrams("TurbineOps", &files, Some(sample_gift_toml()));
        let obs = &artifacts[3];

        assert_eq!(obs.extra_format_ext, "obs.json");
        let body = &obs.extra_format_body;
        assert!(body.contains("\"propagators\": [\"traceparent\", \"tracestate\", \"baggage\"]"));
        assert!(body.contains("\"secretsDetectedInSource\": true"));
        assert!(body.contains("\"turbine_ctrl\""));
        assert!(body.contains("\"SIGTERM_RECEIVED\""));
        assert!(body.contains("\"READINESS_FAIL_503\""));
        assert!(body.contains("\"DRAIN_INFLIGHT_LEASES\""));
        assert!(body.contains("\"FLUSH_TELEMETRY_OTLP\""));
        assert!(body.contains("\"CHECKPOINT_LEDGER\""));
        assert!(body.contains("\"EXIT_0\""));
        assert!(body.contains("\"timeoutFallback\": \"FORCE_ABORT_143\""));
        assert!(obs.mermaid.contains("sigterm_received"));
        assert!(obs.mermaid.contains("otel_collector"));
        assert!(obs.dot.contains("ingress_w3c"));
        assert!(has_balanced_delimiters(body, '{', '}'));
        assert!(has_balanced_delimiters(body, '[', ']'));
    }

    #[test]
    fn handles_empty_project_inputs_cleanly() {
        let empty = BTreeMap::new();
        let artifacts = generate_industrial_ops_diagrams("EmptyPlant", &empty, None);
        assert_eq!(artifacts.len(), 4);
        assert!(
            artifacts[0]
                .extra_format_body
                .contains("package EmptyPlantModel {")
        );
        assert!(artifacts[1].extra_format_body.contains("<sfc>"));
        assert!(
            artifacts[2]
                .extra_format_body
                .contains("\"specVersion\": \"1.5\"")
        );
        assert!(
            artifacts[3]
                .extra_format_body
                .contains("\"secretsDetectedInSource\": false")
        );
    }
}
