// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! `diagrams_enterprise_extra`: Standalone, deterministic Enterprise Engineering
//! Diagram synthesizer for Pure Unified Gift v1.0 source maps.
//!
//! Produces 6 classic enterprise engineering diagrams (bringing the Gift Atlas
//! to 24 total engineering diagram kinds) from a sorted map of
//! `(relative_path -> gift_source)`:
//!
//!   **DFD Data Flow Diagram (Level 0/1)** (`dfd_data_flow`):
//!    External Entities -> Processes -> Data Stores with trust boundaries.
//!
//!   **BPMN 2.0 Cross-Role Swimlane / Activity Diagram** (`bpmn_swimlane`):
//!    Actors/Lanes (Client, API/Entry, Core Design, Storage/Effects) with gateway decisions.
//!
//!   **Full Project Call Graph** (`call_graph`):
//!    Caller -> Callee directed graph with fan-in/fan-out annotations.
//!
//!   **Fault Tree Analysis (FTA)** (`fault_tree_fta`):
//!    Top failure event -> OR/AND gates -> basic fault events
//!    (overflow, guard violation, network partition, timeout).
//!
//!   **Event Storming Diagram** (`event_storming`):
//!    Command -> Aggregate/Design -> Domain Event -> Policy -> Read Model.
//!
//!   **Component & Service Mesh Interaction Topology** (`component_mesh`):
//!    Services, Effect Ports (`Db`, `Http`, `Queue`, `Cache`), and protocol edges.
//!
//! Pure `std` only (`BTreeMap`/`BTreeSet`), `#![forbid(unsafe_code)]`, zero
//! hash-randomized collections, and 100% deterministic output across runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[path = "extra_parts/enterprise_extra_part2.rs"]
mod enterprise_extra_part2;
use enterprise_extra_part2::{build_component_mesh, build_event_storming, build_fault_tree_fta};

/// A single synthesized Enterprise Engineering diagram artifact.
///
/// Tuple conventions:
///
///   `nodes`: `(id, label, kind_or_sublabel, group)`
///
///   `edges`: `(from_id, to_id, label, is_dashed)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnterpriseDiagramArtifact {
    pub id: String,
    pub title: String,
    pub purpose: String,
    pub nodes: Vec<(String, String, String, String)>,
    pub edges: Vec<(String, String, String, bool)>,
    pub mermaid: String,
    pub dot: String,
    pub extra_format_name: String,
    pub extra_format_body: String,
}

/// Generate all 6 deterministic Enterprise Engineering diagrams from a sorted
/// map of Gift source files (`relative_path -> source_text`).
pub fn generate_enterprise_extra_diagrams(
    project_name: &str,
    gift_files: &BTreeMap<String, String>,
) -> Vec<EnterpriseDiagramArtifact> {
    let effective_project = if project_name.trim().is_empty() {
        "gift_project".to_string()
    } else {
        project_name.trim().to_string()
    };

    let model = parse_project(&effective_project, gift_files);

    vec![
        build_dfd_data_flow(&model),
        build_bpmn_swimlane(&model),
        build_call_graph(&model),
        build_fault_tree_fta(&model),
        build_event_storming(&model),
        build_component_mesh(&model),
    ]
}

// ---------------------------------------------------------------------------
// Internal Deterministic Domain Model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TrustZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

impl TrustZone {
    fn as_label(self) -> &'static str {
        match self {
            TrustZone::ZoneA => "Zone A (core_m0)",
            TrustZone::ZoneB => "Zone B (dist_m2)",
            TrustZone::ZoneC => "Zone C (host_adapter)",
        }
    }

    fn short_code(self) -> &'static str {
        match self {
            TrustZone::ZoneA => "ZoneA",
            TrustZone::ZoneB => "ZoneB",
            TrustZone::ZoneC => "ZoneC",
        }
    }
}

#[derive(Debug, Clone)]
struct ParsedDesign {
    name: String,
    states: Vec<String>,
    events: Vec<String>,
    commands: Vec<String>,
    invariants: Vec<String>,
    guards: Vec<String>,
}

#[derive(Debug, Clone)]
struct ParsedFunction {
    name: String,
    zone: TrustZone,
    is_entry: bool,
    is_policy: bool,
    calls: BTreeSet<String>,
    qualified_calls: BTreeSet<(String, String)>,
}

#[derive(Debug, Clone)]
struct ParsedModule {
    name: String,
    imports: BTreeSet<String>,
    declared_effects: BTreeSet<String>,
    records: Vec<String>,
    read_models: Vec<String>,
    designs: Vec<ParsedDesign>,
    functions: Vec<ParsedFunction>,
    has_zone_c: bool,
    has_secret: bool,
    has_overflow_risk: bool,
    has_timeout_logic: bool,
    has_partition_logic: bool,
}

#[derive(Debug, Clone)]
struct ProjectModel {
    project_name: String,
    modules: Vec<ParsedModule>,
    all_effects: BTreeSet<String>,
    all_invariants: Vec<String>,
    all_guards: Vec<String>,
    has_zone_c: bool,
    has_secret: bool,
    has_overflow_risk: bool,
    has_timeout_logic: bool,
    has_partition_logic: bool,
}

#[derive(Debug, Default)]
struct GraphBuilder {
    nodes: Vec<(String, String, String, String)>,
    node_ids: BTreeSet<String>,
    edges: Vec<(String, String, String, bool)>,
    edge_keys: BTreeSet<(String, String, String, bool)>,
}

impl GraphBuilder {
    fn add_node(&mut self, id: &str, label: &str, kind: &str, group: &str) {
        if self.node_ids.insert(id.to_string()) {
            self.nodes.push((
                id.to_string(),
                label.to_string(),
                kind.to_string(),
                group.to_string(),
            ));
        }
    }

    fn add_edge(&mut self, from: &str, to: &str, label: &str, dashed: bool) {
        if !self.node_ids.contains(from) || !self.node_ids.contains(to) {
            return;
        }
        let key = (from.to_string(), to.to_string(), label.to_string(), dashed);
        if self.edge_keys.insert(key.clone()) {
            self.edges.push(key);
        }
    }
}

// ---------------------------------------------------------------------------
// Deterministic Gift Source Extractor
// ---------------------------------------------------------------------------

fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;
    let mut in_string = false;

    while i < len {
        let ch = bytes[i] as char;
        if in_string {
            out.push(ch);
            if ch == '\\' && i + 1 < len {
                i += 1;
                out.push(bytes[i] as char);
            } else if ch == '"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == '/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn extract_leading_ident(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && is_ident_continue(bytes[end]) {
        end += 1;
    }
    Some(&trimmed[..end])
}

fn derive_module_name(path: &str, cleaned_source: &str) -> String {
    for line in cleaned_source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let candidate = rest
                .trim()
                .trim_end_matches(';')
                .trim_end_matches('{')
                .trim();
            if !candidate.is_empty() {
                return candidate.to_string();
            }
        }
    }
    let file_part = path.rsplit('/').next().unwrap_or(path);
    let stem = file_part
        .strip_suffix(".gift")
        .or_else(|| file_part.strip_suffix(".gft"))
        .unwrap_or(file_part);
    if stem.is_empty() {
        "main".to_string()
    } else {
        stem.to_string()
    }
}

fn normalize_effect_port(raw: &str) -> String {
    let clean = raw
        .trim()
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_');
    match clean.to_ascii_lowercase().as_str() {
        "db" | "sql" | "postgres" | "sqlite" | "ledger" | "storage" | "repo" => "Db".to_string(),
        "http" | "https" | "rest" | "rpc" | "grpc" | "webhook" | "net" | "network" => {
            "Http".to_string()
        }
        "queue" | "kafka" | "amqp" | "nats" | "outbox" | "broker" | "bus" | "pubsub" => {
            "Queue".to_string()
        }
        "cache" | "redis" | "memcached" | "kv" => "Cache".to_string(),
        "vault" | "secret" | "kms" => "Vault".to_string(),
        "clock" | "time" | "timer" => "Clock".to_string(),
        "audit" | "log" | "telemetry" | "metrics" => "Audit".to_string(),
        _ => clean.to_string(),
    }
}

fn parse_effect_list(text: &str, target: &mut BTreeSet<String>) {
    for part in text.split([',', '+', '|']) {
        let tok = part.trim();
        if let Some(ident) = extract_leading_ident(tok) {
            let normalized = normalize_effect_port(ident);
            if !normalized.is_empty() {
                target.insert(normalized);
            }
        }
    }
}

fn extract_bracket_effects(signature: &str, target: &mut BTreeSet<String>) {
    if let Some(idx) = signature.find("![") {
        let rest = &signature[idx + 2..];
        if let Some(end) = rest.find(']') {
            parse_effect_list(&rest[..end], target);
        }
    }
    if let Some(idx) = signature.find("effects(") {
        let rest = &signature[idx + 8..];
        if let Some(end) = rest.find(')') {
            parse_effect_list(&rest[..end], target);
        }
    }
    if let Some(idx) = signature.find(" with ") {
        let rest = &signature[idx + 6..];
        let end = rest.find('{').unwrap_or(rest.len());
        parse_effect_list(&rest[..end], target);
    }
    if let Some(idx) = signature.find(" uses ") {
        let rest = &signature[idx + 6..];
        let end = rest.find('{').unwrap_or(rest.len());
        parse_effect_list(&rest[..end], target);
    }
}

fn is_call_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "if" | "else"
            | "while"
            | "for"
            | "loop"
            | "match"
            | "return"
            | "let"
            | "fn"
            | "pub"
            | "async"
            | "await"
            | "design"
            | "state"
            | "event"
            | "command"
            | "invariant"
            | "guard"
            | "record"
            | "struct"
            | "enum"
            | "type"
            | "effect"
            | "import"
            | "use"
            | "module"
            | "Some"
            | "None"
            | "Ok"
            | "Err"
            | "require"
            | "ensure"
            | "assert"
            | "vec"
            | "true"
            | "false"
    )
}

fn scan_calls_in_body(
    body: &str,
    calls: &mut BTreeSet<String>,
    qualified_calls: &mut BTreeSet<(String, String)>,
    inferred_effects: &mut BTreeSet<String>,
) {
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut in_string = false;

    while i < len {
        let b = bytes[i];
        if in_string {
            if b == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_continue(bytes[i]) {
                i += 1;
            }
            let first = &body[start..i];
            let mut j = i;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && bytes[j] == b'.' {
                let mut k = j + 1;
                while k < len && bytes[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k < len && is_ident_start(bytes[k]) {
                    let m_start = k;
                    k += 1;
                    while k < len && is_ident_continue(bytes[k]) {
                        k += 1;
                    }
                    let method = &body[m_start..k];
                    let mut p = k;
                    while p < len && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < len && bytes[p] == b'(' {
                        qualified_calls.insert((first.to_string(), method.to_string()));
                        let norm = normalize_effect_port(first);
                        if matches!(
                            norm.as_str(),
                            "Db" | "Http" | "Queue" | "Cache" | "Vault" | "Clock" | "Audit"
                        ) {
                            inferred_effects.insert(norm);
                        }
                        i = k;
                        continue;
                    }
                }
            } else if j < len && bytes[j] == b'(' && !is_call_keyword(first) {
                calls.insert(first.to_string());
            }
            continue;
        }
        i += 1;
    }
}

fn collect_block_from_lines(lines: &[&str], start_idx: usize) -> (String, usize) {
    let mut body = String::new();
    let mut depth: i32 = 0;
    let mut saw_open = false;
    let mut idx = start_idx;

    while idx < lines.len() {
        let line = lines[idx];
        let mut in_string = false;
        let bytes = line.as_bytes();
        let mut c = 0;
        while c < bytes.len() {
            let b = bytes[c];
            if in_string {
                if b == b'\\' && c + 1 < bytes.len() {
                    c += 2;
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
            } else if b == b'"' {
                in_string = true;
            } else if b == b'{' {
                depth += 1;
                saw_open = true;
            } else if b == b'}' {
                depth -= 1;
            }
            c += 1;
        }
        body.push_str(line);
        body.push('\n');
        if saw_open && depth <= 0 {
            return (body, idx);
        }
        if !saw_open && line.trim().ends_with(';') {
            return (body, idx);
        }
        idx += 1;
    }
    (body, lines.len().saturating_sub(1))
}

fn parse_design_block(name: &str, block: &str) -> ParsedDesign {
    let mut states = Vec::new();
    let mut events = Vec::new();
    let mut commands = Vec::new();
    let mut invariants = Vec::new();
    let mut guards = Vec::new();

    for line in block.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("state ") {
            if let Some(ident) = extract_leading_ident(rest)
                && !states.iter().any(|s| s == ident)
            {
                states.push(ident.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("event ") {
            if let Some(ident) = extract_leading_ident(rest)
                && !events.iter().any(|e| e == ident)
            {
                events.push(ident.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("on ") {
            if let Some(ident) = extract_leading_ident(rest)
                && !events.iter().any(|e| e == ident)
            {
                events.push(ident.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("command ") {
            if let Some(ident) = extract_leading_ident(rest)
                && !commands.iter().any(|c| c == ident)
            {
                commands.push(ident.to_string());
            }
        } else if let Some(rest) = trimmed.strip_prefix("invariant ") {
            let expr = rest.trim().trim_end_matches(';').trim();
            if !expr.is_empty() {
                invariants.push(expr.to_string());
            }
        } else if let Some(rest) = trimmed
            .strip_prefix("guard ")
            .or_else(|| trimmed.strip_prefix("when "))
            .or_else(|| trimmed.strip_prefix("require "))
        {
            let expr = rest
                .trim()
                .trim_end_matches('{')
                .trim_end_matches(';')
                .trim();
            if !expr.is_empty() {
                guards.push(expr.to_string());
            }
        }
    }

    ParsedDesign {
        name: name.to_string(),
        states,
        events,
        commands,
        invariants,
        guards,
    }
}

fn parse_module(path: &str, raw_source: &str) -> ParsedModule {
    let cleaned = strip_comments(raw_source);
    let module_name = derive_module_name(path, &cleaned);
    let mut imports = BTreeSet::new();
    let mut declared_effects = BTreeSet::new();
    let mut records = Vec::new();
    let mut read_models = Vec::new();
    let mut designs = Vec::new();
    let mut functions = Vec::new();

    let lower_all = cleaned.to_ascii_lowercase();
    let has_zone_c = lower_all.contains("zone_c")
        || lower_all.contains("zone c")
        || lower_all.contains("host_adapter")
        || lower_all.contains("extern ")
        || lower_all.contains("ffi");
    let has_secret = lower_all.contains("secret") || lower_all.contains("vault");
    let has_overflow_risk = lower_all.contains("overflow")
        || lower_all.contains("checked_")
        || lower_all.contains("saturating_")
        || lower_all.contains("u64")
        || lower_all.contains("i64")
        || lower_all.contains("decimal");
    let has_timeout_logic = lower_all.contains("timeout")
        || lower_all.contains("deadline")
        || lower_all.contains("clock");
    let has_partition_logic = lower_all.contains("partition")
        || lower_all.contains("quorum")
        || lower_all.contains("retry")
        || lower_all.contains("saga")
        || lower_all.contains("outbox");

    let lines: Vec<&str> = cleaned.lines().collect();
    let mut idx = 0;
    let mut pending_zone: Option<TrustZone> = None;

    while idx < lines.len() {
        let trimmed = lines[idx].trim();

        if trimmed.starts_with("@zone(") || trimmed.starts_with("#[zone(") {
            let low = trimmed.to_ascii_lowercase();
            if low.contains("zone_c") || low.contains("host") || low.contains("ffi") {
                pending_zone = Some(TrustZone::ZoneC);
            } else if low.contains("zone_b") || low.contains("dist") {
                pending_zone = Some(TrustZone::ZoneB);
            } else {
                pending_zone = Some(TrustZone::ZoneA);
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("import ")
            .or_else(|| trimmed.strip_prefix("use "))
        {
            let target = rest
                .trim()
                .trim_end_matches(';')
                .split("::")
                .next()
                .unwrap_or("")
                .split('.')
                .next()
                .unwrap_or("")
                .trim();
            if !target.is_empty() && target != "std" {
                imports.insert(target.to_string());
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("effect ")
            .or_else(|| trimmed.strip_prefix("pub effect "))
        {
            if let Some(ident) = extract_leading_ident(rest) {
                declared_effects.insert(normalize_effect_port(ident));
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("view ")
            .or_else(|| trimmed.strip_prefix("pub view "))
            .or_else(|| trimmed.strip_prefix("projection "))
            .or_else(|| trimmed.strip_prefix("pub projection "))
        {
            if let Some(ident) = extract_leading_ident(rest) {
                read_models.push(ident.to_string());
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("record ")
            .or_else(|| trimmed.strip_prefix("pub record "))
            .or_else(|| trimmed.strip_prefix("struct "))
            .or_else(|| trimmed.strip_prefix("pub struct "))
        {
            if let Some(ident) = extract_leading_ident(rest) {
                let low = ident.to_ascii_lowercase();
                if low.contains("view")
                    || low.contains("readmodel")
                    || low.contains("projection")
                    || low.contains("summary")
                {
                    read_models.push(ident.to_string());
                } else {
                    records.push(ident.to_string());
                }
            }
            idx += 1;
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("design ")
            .or_else(|| trimmed.strip_prefix("pub design "))
            && let Some(name) = extract_leading_ident(rest)
        {
            let (block, end_idx) = collect_block_from_lines(&lines, idx);
            designs.push(parse_design_block(name, &block));
            idx = end_idx + 1;
            pending_zone = None;
            continue;
        }

        let fn_rest = trimmed
            .strip_prefix("pub async fn ")
            .or_else(|| trimmed.strip_prefix("pub entry fn "))
            .or_else(|| trimmed.strip_prefix("pub handler fn "))
            .or_else(|| trimmed.strip_prefix("pub policy fn "))
            .or_else(|| trimmed.strip_prefix("entry fn "))
            .or_else(|| trimmed.strip_prefix("handler fn "))
            .or_else(|| trimmed.strip_prefix("policy fn "))
            .or_else(|| trimmed.strip_prefix("async fn "))
            .or_else(|| trimmed.strip_prefix("pub fn "))
            .or_else(|| trimmed.strip_prefix("fn "));

        if let Some(rest) = fn_rest
            && let Some(fn_name) = extract_leading_ident(rest)
        {
            let (block, end_idx) = collect_block_from_lines(&lines, idx);
            let mut fn_effects = BTreeSet::new();
            extract_bracket_effects(trimmed, &mut fn_effects);
            let mut calls = BTreeSet::new();
            let mut qualified_calls = BTreeSet::new();
            scan_calls_in_body(&block, &mut calls, &mut qualified_calls, &mut fn_effects);
            calls.remove(fn_name);
            if let Some(brace_pos) = block.find('{') {
                let body_only = &block[brace_pos + 1..];
                let self_call_pattern = format!("{fn_name}(");
                if body_only.contains(&self_call_pattern) {
                    calls.insert(fn_name.to_string());
                }
            }

            for eff in &fn_effects {
                declared_effects.insert(eff.clone());
            }

            let low_name = fn_name.to_ascii_lowercase();
            let is_entry = trimmed.contains("entry fn")
                || trimmed.contains("handler fn")
                || low_name.starts_with("handle_")
                || low_name.starts_with("api_")
                || low_name.starts_with("on_")
                || low_name == "main"
                || low_name.contains("ingress")
                || low_name.contains("endpoint");
            let is_policy = trimmed.contains("policy fn")
                || low_name.starts_with("policy_")
                || low_name.starts_with("react_")
                || low_name.contains("notify")
                || low_name.contains("audit")
                || low_name.contains("project_");

            let zone = if let Some(z) = pending_zone.take() {
                z
            } else if block.to_ascii_lowercase().contains("extern ")
                || block.to_ascii_lowercase().contains("host_adapter")
            {
                TrustZone::ZoneC
            } else if !fn_effects.is_empty() || is_entry {
                TrustZone::ZoneB
            } else {
                TrustZone::ZoneA
            };

            functions.push(ParsedFunction {
                name: fn_name.to_string(),
                zone,
                is_entry,
                is_policy,
                calls,
                qualified_calls,
            });

            idx = end_idx + 1;
            continue;
        }

        idx += 1;
    }

    ParsedModule {
        name: module_name,
        imports,
        declared_effects,
        records,
        read_models,
        designs,
        functions,
        has_zone_c,
        has_secret,
        has_overflow_risk,
        has_timeout_logic,
        has_partition_logic,
    }
}

fn parse_project(project_name: &str, gift_files: &BTreeMap<String, String>) -> ProjectModel {
    let mut modules = Vec::new();
    let mut all_effects = BTreeSet::new();
    let mut all_invariants = Vec::new();
    let mut all_guards = Vec::new();
    let mut has_zone_c = false;
    let mut has_secret = false;
    let mut has_overflow_risk = false;
    let mut has_timeout_logic = false;
    let mut has_partition_logic = false;

    for (path, source) in gift_files {
        let parsed = parse_module(path, source);
        for eff in &parsed.declared_effects {
            all_effects.insert(eff.clone());
        }
        for design in &parsed.designs {
            for inv in &design.invariants {
                if !all_invariants.iter().any(|x| x == inv) {
                    all_invariants.push(inv.clone());
                }
            }
            for grd in &design.guards {
                if !all_guards.iter().any(|x| x == grd) {
                    all_guards.push(grd.clone());
                }
            }
        }
        has_zone_c |= parsed.has_zone_c;
        has_secret |= parsed.has_secret;
        has_overflow_risk |= parsed.has_overflow_risk;
        has_timeout_logic |= parsed.has_timeout_logic;
        has_partition_logic |= parsed.has_partition_logic;
        modules.push(parsed);
    }

    ProjectModel {
        project_name: project_name.to_string(),
        modules,
        all_effects,
        all_invariants,
        all_guards,
        has_zone_c,
        has_secret,
        has_overflow_risk,
        has_timeout_logic,
        has_partition_logic,
    }
}

// ---------------------------------------------------------------------------
// Escaping & Formatting Helpers
// ---------------------------------------------------------------------------

fn sanitize_id(prefix: &str, raw: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + raw.len() + 2);
    out.push_str(prefix);
    out.push('_');
    let mut prev_underscore = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.len() <= prefix.len() {
        out.push_str("_item");
    }
    out
}

fn escape_mermaid(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "'")
        .replace('\n', " ")
        .replace('\r', "")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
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

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn escape_csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        let doubled = s.replace('"', "\"\"");
        format!("\"{doubled}\"")
    } else {
        s.to_string()
    }
}

fn escape_yaml_str(s: &str) -> String {
    format!("\"{}\"", escape_json(s))
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

// ---------------------------------------------------------------------------
// 1. DFD Data Flow Diagram (Level 0/1)
// ---------------------------------------------------------------------------

fn build_dfd_data_flow(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut g = GraphBuilder::default();

    // External Entities (Untrusted Perimeter)
    let mut external_entities: Vec<(String, String)> = vec![(
        "ee_client".to_string(),
        "External Client / API Caller".to_string(),
    )];
    if model.all_effects.contains("Http") {
        external_entities.push((
            "ee_partner_http".to_string(),
            "Upstream HTTP / Webhook Partner".to_string(),
        ));
    }
    if model.has_zone_c {
        external_entities.push((
            "ee_host_runtime".to_string(),
            "Zone C Native Host Runtime".to_string(),
        ));
    }
    for (id, label) in &external_entities {
        g.add_node(id, label, "external_entity", "entry");
    }

    // Processes across Trust Boundaries
    let mut ingress_procs: Vec<(String, String)> = Vec::new();
    let mut core_procs: Vec<(String, String)> = Vec::new();
    let mut effect_procs: Vec<(String, String)> = Vec::new();

    for module in &model.modules {
        for func in &module.functions {
            if func.is_entry {
                let pid = sanitize_id("p1_ingress", &format!("{}_{}", module.name, func.name));
                ingress_procs.push((pid, format!("P1: {}.{}", module.name, func.name)));
            }
        }
        for design in &module.designs {
            let pid = sanitize_id("p2_core", &format!("{}_{}", module.name, design.name));
            let state_suffix = if design.states.is_empty() {
                String::new()
            } else {
                format!(" ({} states)", design.states.len())
            };
            core_procs.push((
                pid,
                format!("P2: {} Design Engine{}", design.name, state_suffix),
            ));
        }
    }

    if ingress_procs.is_empty() {
        ingress_procs.push((
            "p1_ingress_gateway".to_string(),
            format!("P1.0: {} Ingress & Validation", model.project_name),
        ));
    }
    if core_procs.is_empty() {
        core_procs.push((
            "p2_core_domain".to_string(),
            format!("P2.0: {} Core Domain Logic", model.project_name),
        ));
    }
    effect_procs.push((
        "p3_effect_dispatcher".to_string(),
        "P3.0: Typed Effect Dispatcher".to_string(),
    ));
    if model.has_zone_c {
        effect_procs.push((
            "p4_zone_c_adapter".to_string(),
            "P4.0: Zone C Host-Adapter Gate".to_string(),
        ));
    }

    for (id, label) in &ingress_procs {
        g.add_node(id, label, "process_ingress", "http");
    }
    for (id, label) in &core_procs {
        g.add_node(id, label, "process_core", "core");
    }
    for (id, label) in &effect_procs {
        g.add_node(id, label, "process_effect", "workflow");
    }

    // Data Stores
    let mut data_stores: Vec<(String, String)> = Vec::new();
    if model.all_effects.contains("Db") || model.modules.is_empty() {
        data_stores.push((
            "ds_primary_db".to_string(),
            "D1: Primary DB / Ledger".to_string(),
        ));
    }
    if model.all_effects.contains("Cache") {
        data_stores.push(("ds_cache".to_string(), "D2: Low-Latency Cache".to_string()));
    }
    if model.all_effects.contains("Queue") {
        data_stores.push((
            "ds_outbox_queue".to_string(),
            "D3: Durable Event Queue".to_string(),
        ));
    }
    if model.all_effects.contains("Vault") || model.has_secret {
        data_stores.push((
            "ds_secret_vault".to_string(),
            "D4: Secret & Key Vault".to_string(),
        ));
    }
    if data_stores.is_empty() {
        data_stores.push((
            "ds_state_store".to_string(),
            "D1: Domain State Store".to_string(),
        ));
    }
    for (id, label) in &data_stores {
        g.add_node(id, label, "data_store", "storage");
    }

    // Flows
    let first_ingress = ingress_procs[0].0.clone();
    for (ing_id, _) in &ingress_procs {
        g.add_edge("ee_client", ing_id, "Untrusted Request", false);
        g.add_edge(ing_id, "ee_client", "Validated Response", true);
        for (core_id, _) in &core_procs {
            g.add_edge(ing_id, core_id, "Sanitized Command", false);
        }
    }
    for (core_id, _) in &core_procs {
        g.add_edge(
            core_id,
            "p3_effect_dispatcher",
            "State Delta / Effect Intent",
            false,
        );
        g.add_edge("p3_effect_dispatcher", core_id, "Effect Result", true);
    }
    for (ds_id, ds_label) in &data_stores {
        let flow_label = if ds_label.contains("Queue") {
            "Publish Event"
        } else if ds_label.contains("Vault") {
            "Fetch Scoped Secret"
        } else {
            "Read / Write Record"
        };
        g.add_edge("p3_effect_dispatcher", ds_id, flow_label, false);
        g.add_edge(ds_id, "p3_effect_dispatcher", "Query / Ack", true);
    }
    if model.all_effects.contains("Http") {
        g.add_edge(
            "p3_effect_dispatcher",
            "ee_partner_http",
            "Outbound HTTPS Call",
            false,
        );
        g.add_edge("ee_partner_http", &first_ingress, "Signed Webhook", true);
    }
    if model.has_zone_c {
        g.add_edge(
            "p3_effect_dispatcher",
            "p4_zone_c_adapter",
            "Bounded FFI Envelope",
            false,
        );
        g.add_edge(
            "p4_zone_c_adapter",
            "ee_host_runtime",
            "Isolated Host Call",
            false,
        );
    }

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart LR");
    let _ = writeln!(
        mermaid,
        "  subgraph TB_External[\"Trust Boundary: External / Untrusted\"]"
    );
    for (id, label) in &external_entities {
        let _ = writeln!(mermaid, "    {}[\"{}\"]", id, escape_mermaid(label));
    }
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(
        mermaid,
        "  subgraph TB_ZoneB_Ingress[\"Trust Boundary: Zone B Ingress (dist_m2)\"]"
    );
    for (id, label) in &ingress_procs {
        let _ = writeln!(mermaid, "    {}((\"{}\"))", id, escape_mermaid(label));
    }
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(
        mermaid,
        "  subgraph TB_ZoneA_Core[\"Trust Boundary: Zone A Pure Core (core_m0)\"]"
    );
    for (id, label) in &core_procs {
        let _ = writeln!(mermaid, "    {}((\"{}\"))", id, escape_mermaid(label));
    }
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(
        mermaid,
        "  subgraph TB_ZoneB_Effects[\"Trust Boundary: Zone B Effects & Data Stores\"]"
    );
    for (id, label) in &effect_procs {
        let _ = writeln!(mermaid, "    {}((\"{}\"))", id, escape_mermaid(label));
    }
    for (id, label) in &data_stores {
        let _ = writeln!(mermaid, "    {}[(\"{}\")]", id, escape_mermaid(label));
    }
    let _ = writeln!(mermaid, "  end");
    for (from, to, label, dashed) in &g.edges {
        let arrow = if *dashed { "-.->" } else { "-->" };
        let _ = writeln!(
            mermaid,
            "  {} {}|\"{}\"| {}",
            from,
            arrow,
            escape_mermaid(label),
            to
        );
    }

    // DOT
    let mut dot = String::new();
    let _ = writeln!(dot, "digraph dfd_data_flow {{");
    let _ = writeln!(dot, "  rankdir=LR;");
    let _ = writeln!(dot, "  node [fontname=\"Helvetica\", fontsize=10];");
    let _ = writeln!(
        dot,
        "  subgraph cluster_external {{ label=\"Trust Boundary: External\"; style=dashed; color=\"#e11d48\";"
    );
    for (id, label) in &external_entities {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=box];",
            id,
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_zone_b_ingress {{ label=\"Trust Boundary: Zone B Ingress\"; style=dashed; color=\"#d97706\";"
    );
    for (id, label) in &ingress_procs {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=circle];",
            id,
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_zone_a_core {{ label=\"Trust Boundary: Zone A Pure Core\"; style=dashed; color=\"#2563eb\";"
    );
    for (id, label) in &core_procs {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=circle];",
            id,
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_zone_b_storage {{ label=\"Trust Boundary: Zone B Effects & Stores\"; style=dashed; color=\"#059669\";"
    );
    for (id, label) in &effect_procs {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=circle];",
            id,
            escape_dot(label)
        );
    }
    for (id, label) in &data_stores {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=cylinder];",
            id,
            escape_dot(label)
        );
    }
    let _ = writeln!(dot, "  }}");
    for (from, to, label, dashed) in &g.edges {
        let style = if *dashed { ", style=dashed" } else { "" };
        let _ = writeln!(
            dot,
            "  {} -> {} [label=\"{}\"{}];",
            from,
            to,
            escape_dot(label),
            style
        );
    }
    let _ = writeln!(dot, "}}");

    // Extra Format: DFD Threat-Model JSON
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"diagram\": \"dfd_data_flow\",");
    let _ = writeln!(json, "  \"level\": \"0/1\",");
    let _ = writeln!(
        json,
        "  \"project\": \"{}\",",
        escape_json(&model.project_name)
    );
    let _ = writeln!(
        json,
        "  \"trust_boundaries\": [\"External\", \"ZoneB_Ingress\", \"ZoneA_Core\", \"ZoneB_Storage\"{}],",
        if model.has_zone_c {
            ", \"ZoneC_Host\""
        } else {
            ""
        }
    );
    let _ = writeln!(json, "  \"nodes\": [");
    for (idx, (id, label, kind, group)) in g.nodes.iter().enumerate() {
        let comma = if idx + 1 < g.nodes.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "    {{\"id\": \"{}\", \"label\": \"{}\", \"kind\": \"{}\", \"boundary_group\": \"{}\"}}{}",
            escape_json(id),
            escape_json(label),
            escape_json(kind),
            escape_json(group),
            comma
        );
    }
    let _ = writeln!(json, "  ],");
    let _ = writeln!(json, "  \"data_flows\": [");
    for (idx, (from, to, label, dashed)) in g.edges.iter().enumerate() {
        let comma = if idx + 1 < g.edges.len() { "," } else { "" };
        let crosses = from.starts_with("ee_")
            || to.starts_with("ee_")
            || (from.starts_with("p1_") && to.starts_with("p2_"))
            || (from.starts_with("p2_") && to.starts_with("p3_"));
        let _ = writeln!(
            json,
            "    {{\"from\": \"{}\", \"to\": \"{}\", \"label\": \"{}\", \"async_or_return\": {}, \"crosses_trust_boundary\": {}}}{}",
            escape_json(from),
            escape_json(to),
            escape_json(label),
            dashed,
            crosses,
            comma
        );
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    EnterpriseDiagramArtifact {
        id: "dfd_data_flow".to_string(),
        title: "DFD Data Flow Diagram (Level 0/1)".to_string(),
        purpose: "Maps External Entities, Processes, and Data Stores across explicit Zone A/B/C trust boundaries for threat modeling and data lineage.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "DFD Threat-Model JSON".to_string(),
        extra_format_body: json,
    }
}

// ---------------------------------------------------------------------------
// 2. BPMN 2.0 Cross-Role Swimlane / Activity Diagram
// ---------------------------------------------------------------------------

fn build_bpmn_swimlane(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut g = GraphBuilder::default();

    let entry_label = model
        .modules
        .iter()
        .flat_map(|m| m.functions.iter())
        .find(|f| f.is_entry)
        .map(|f| format!("Receive & Parse ({})", f.name))
        .unwrap_or_else(|| format!("Receive & Parse ({} API)", model.project_name));

    let design_label = model
        .modules
        .iter()
        .flat_map(|m| m.designs.iter())
        .next()
        .map(|d| format!("Execute {} State Machine", d.name))
        .unwrap_or_else(|| format!("Execute {} Core Design", model.project_name));

    let guard_label = model
        .all_guards
        .first()
        .or_else(|| model.all_invariants.first())
        .map(|expr| format!("XOR: Guard ({})?", truncate_label(expr, 28)))
        .unwrap_or_else(|| "XOR: Domain Invariants Hold?".to_string());

    let mut effect_tasks: Vec<(String, String)> = Vec::new();
    for port in ["Db", "Http", "Queue", "Cache"] {
        if model.all_effects.contains(port) {
            let tid = sanitize_id("task_eff", port);
            let label = match port {
                "Db" => "Commit Db Transaction".to_string(),
                "Http" => "Invoke External Http Port".to_string(),
                "Queue" => "Publish Queue / Outbox Event".to_string(),
                "Cache" => "Refresh Cache Entry".to_string(),
                _ => format!("Invoke {port} Effect"),
            };
            effect_tasks.push((tid, label));
        }
    }
    if effect_tasks.is_empty() {
        effect_tasks.push((
            "task_eff_db".to_string(),
            "Persist State & Effects".to_string(),
        ));
    }
    let has_parallel_effects = effect_tasks.len() > 1;

    // Lane 1: Client
    g.add_node(
        "bpmn_start",
        "Start: Client Request",
        "start_event",
        "entry",
    );
    g.add_node("task_client_send", "Submit Signed Command", "task", "entry");
    g.add_node(
        "bpmn_end_ok",
        "End: Confirmed Response",
        "end_event",
        "entry",
    );
    g.add_node(
        "bpmn_end_err",
        "End: Rejected / Error",
        "end_event",
        "fault",
    );

    // Lane 2: API/Entry
    g.add_node("task_api_ingress", &entry_label, "task", "http");
    g.add_node(
        "gw_api_valid",
        "XOR: Auth & Schema Valid?",
        "xor_gateway",
        "gate",
    );
    g.add_node("task_api_reply", "Format & Return Response", "task", "http");

    // Lane 3: Core Design
    g.add_node("task_core_design", &design_label, "task", "core");
    g.add_node("gw_core_guard", &guard_label, "xor_gateway", "gate");
    g.add_node(
        "task_core_compensate",
        "Emit Rejection / Compensation",
        "task",
        "fault",
    );

    // Lane 4: Storage/Effects
    if has_parallel_effects {
        g.add_node(
            "gw_eff_fork",
            "AND: Fork Effect Ports",
            "and_gateway",
            "gate",
        );
        g.add_node("gw_eff_join", "AND: Join Effect Ack", "and_gateway", "gate");
    }
    for (tid, tlabel) in &effect_tasks {
        g.add_node(tid, tlabel, "task", "storage");
    }

    // Sequence flows
    g.add_edge("bpmn_start", "task_client_send", "Initiate", false);
    g.add_edge("task_client_send", "task_api_ingress", "Request", false);
    g.add_edge("task_api_ingress", "gw_api_valid", "Validate", false);
    g.add_edge("gw_api_valid", "task_core_design", "Yes (Valid)", false);
    g.add_edge("gw_api_valid", "bpmn_end_err", "No (4xx Reject)", true);
    g.add_edge(
        "task_core_design",
        "gw_core_guard",
        "Check Invariants",
        false,
    );
    g.add_edge(
        "gw_core_guard",
        "task_core_compensate",
        "No (Violation)",
        true,
    );
    g.add_edge("task_core_compensate", "bpmn_end_err", "Domain Error", true);

    if has_parallel_effects {
        g.add_edge("gw_core_guard", "gw_eff_fork", "Yes (Approved)", false);
        for (tid, _) in &effect_tasks {
            g.add_edge("gw_eff_fork", tid, "Dispatch", false);
            g.add_edge(tid, "gw_eff_join", "Ack", false);
        }
        g.add_edge("gw_eff_join", "task_api_reply", "Committed", false);
    } else {
        let only_eff = effect_tasks[0].0.clone();
        g.add_edge("gw_core_guard", &only_eff, "Yes (Approved)", false);
        g.add_edge(&only_eff, "task_api_reply", "Committed", false);
    }
    g.add_edge("task_api_reply", "bpmn_end_ok", "200 OK", false);

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart TB");
    let _ = writeln!(mermaid, "  subgraph Lane_Client[\"Lane: Client\"]");
    let _ = writeln!(mermaid, "    bpmn_start((\"Start: Client Request\"))");
    let _ = writeln!(mermaid, "    task_client_send[\"Submit Signed Command\"]");
    let _ = writeln!(mermaid, "    bpmn_end_ok(((\"End: Confirmed Response\")))");
    let _ = writeln!(mermaid, "    bpmn_end_err(((\"End: Rejected / Error\")))");
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(mermaid, "  subgraph Lane_ApiEntry[\"Lane: API/Entry\"]");
    let _ = writeln!(
        mermaid,
        "    task_api_ingress[\"{}\"]",
        escape_mermaid(&entry_label)
    );
    let _ = writeln!(mermaid, "    gw_api_valid{{\"XOR: Auth & Schema Valid?\"}}");
    let _ = writeln!(mermaid, "    task_api_reply[\"Format & Return Response\"]");
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(mermaid, "  subgraph Lane_CoreDesign[\"Lane: Core Design\"]");
    let _ = writeln!(
        mermaid,
        "    task_core_design[\"{}\"]",
        escape_mermaid(&design_label)
    );
    let _ = writeln!(
        mermaid,
        "    gw_core_guard{{\"{}\"}}",
        escape_mermaid(&guard_label)
    );
    let _ = writeln!(
        mermaid,
        "    task_core_compensate[\"Emit Rejection / Compensation\"]"
    );
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(
        mermaid,
        "  subgraph Lane_StorageEffects[\"Lane: Storage/Effects\"]"
    );
    if has_parallel_effects {
        let _ = writeln!(mermaid, "    gw_eff_fork{{\"AND: Fork Effect Ports\"}}");
    }
    for (tid, tlabel) in &effect_tasks {
        let _ = writeln!(mermaid, "    {}[\"{}\"]", tid, escape_mermaid(tlabel));
    }
    if has_parallel_effects {
        let _ = writeln!(mermaid, "    gw_eff_join{{\"AND: Join Effect Ack\"}}");
    }
    let _ = writeln!(mermaid, "  end");
    for (from, to, label, dashed) in &g.edges {
        let arrow = if *dashed { "-.->" } else { "-->" };
        let _ = writeln!(
            mermaid,
            "  {} {}|\"{}\"| {}",
            from,
            arrow,
            escape_mermaid(label),
            to
        );
    }

    // DOT
    let mut dot = String::new();
    let _ = writeln!(dot, "digraph bpmn_swimlane {{");
    let _ = writeln!(dot, "  rankdir=TB;");
    let _ = writeln!(dot, "  node [fontname=\"Helvetica\", fontsize=10];");
    let _ = writeln!(
        dot,
        "  subgraph cluster_lane_client {{ label=\"Client\"; style=filled; color=\"#e0e7ff\"; fillcolor=\"#eef2ff\";"
    );
    let _ = writeln!(dot, "    bpmn_start [label=\"Start\", shape=circle];");
    let _ = writeln!(
        dot,
        "    task_client_send [label=\"Submit Signed Command\", shape=box, style=rounded];"
    );
    let _ = writeln!(
        dot,
        "    bpmn_end_ok [label=\"Confirmed\", shape=doublecircle];"
    );
    let _ = writeln!(
        dot,
        "    bpmn_end_err [label=\"Rejected\", shape=doublecircle, color=\"#e11d48\"];"
    );
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_lane_api {{ label=\"API/Entry\"; style=filled; color=\"#cffafe\"; fillcolor=\"#ecfeff\";"
    );
    let _ = writeln!(
        dot,
        "    task_api_ingress [label=\"{}\", shape=box, style=rounded];",
        escape_dot(&entry_label)
    );
    let _ = writeln!(
        dot,
        "    gw_api_valid [label=\"XOR: Valid?\", shape=diamond];"
    );
    let _ = writeln!(
        dot,
        "    task_api_reply [label=\"Format & Return Response\", shape=box, style=rounded];"
    );
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_lane_core {{ label=\"Core Design\"; style=filled; color=\"#fef3c7\"; fillcolor=\"#fffbeb\";"
    );
    let _ = writeln!(
        dot,
        "    task_core_design [label=\"{}\", shape=box, style=rounded];",
        escape_dot(&design_label)
    );
    let _ = writeln!(
        dot,
        "    gw_core_guard [label=\"{}\", shape=diamond];",
        escape_dot(&guard_label)
    );
    let _ = writeln!(
        dot,
        "    task_core_compensate [label=\"Emit Rejection / Compensation\", shape=box, style=rounded];"
    );
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_lane_storage {{ label=\"Storage/Effects\"; style=filled; color=\"#d1fae5\"; fillcolor=\"#ecfdf5\";"
    );
    if has_parallel_effects {
        let _ = writeln!(dot, "    gw_eff_fork [label=\"AND Fork\", shape=diamond];");
    }
    for (tid, tlabel) in &effect_tasks {
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\", shape=box, style=rounded];",
            tid,
            escape_dot(tlabel)
        );
    }
    if has_parallel_effects {
        let _ = writeln!(dot, "    gw_eff_join [label=\"AND Join\", shape=diamond];");
    }
    let _ = writeln!(dot, "  }}");
    for (from, to, label, dashed) in &g.edges {
        let style = if *dashed { ", style=dashed" } else { "" };
        let _ = writeln!(
            dot,
            "  {} -> {} [label=\"{}\"{}];",
            from,
            to,
            escape_dot(label),
            style
        );
    }
    let _ = writeln!(dot, "}}");

    // Extra Format: BPMN 2.0 XML
    let mut xml = String::new();
    let _ = writeln!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
    let _ = writeln!(
        xml,
        "<bpmn:definitions xmlns:bpmn=\"http://www.omg.org/spec/BPMN/20100524/MODEL\" id=\"defs_{}\" targetNamespace=\"https://gift-lang.org/bpmn\">",
        sanitize_id("pkg", &model.project_name)
    );
    let _ = writeln!(
        xml,
        "  <bpmn:process id=\"proc_{}\" name=\"{}\" isExecutable=\"false\">",
        sanitize_id("proc", &model.project_name),
        escape_xml(&model.project_name)
    );
    let _ = writeln!(xml, "    <bpmn:laneSet id=\"laneset_main\">");
    let _ = writeln!(xml, "      <bpmn:lane id=\"lane_client\" name=\"Client\">");
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>bpmn_start</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>task_client_send</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>bpmn_end_ok</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>bpmn_end_err</bpmn:flowNodeRef>"
    );
    let _ = writeln!(xml, "      </bpmn:lane>");
    let _ = writeln!(
        xml,
        "      <bpmn:lane id=\"lane_api_entry\" name=\"API/Entry\">"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>task_api_ingress</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>gw_api_valid</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>task_api_reply</bpmn:flowNodeRef>"
    );
    let _ = writeln!(xml, "      </bpmn:lane>");
    let _ = writeln!(
        xml,
        "      <bpmn:lane id=\"lane_core_design\" name=\"Core Design\">"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>task_core_design</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>gw_core_guard</bpmn:flowNodeRef>"
    );
    let _ = writeln!(
        xml,
        "        <bpmn:flowNodeRef>task_core_compensate</bpmn:flowNodeRef>"
    );
    let _ = writeln!(xml, "      </bpmn:lane>");
    let _ = writeln!(
        xml,
        "      <bpmn:lane id=\"lane_storage_effects\" name=\"Storage/Effects\">"
    );
    if has_parallel_effects {
        let _ = writeln!(
            xml,
            "        <bpmn:flowNodeRef>gw_eff_fork</bpmn:flowNodeRef>"
        );
    }
    for (tid, _) in &effect_tasks {
        let _ = writeln!(
            xml,
            "        <bpmn:flowNodeRef>{}</bpmn:flowNodeRef>",
            escape_xml(tid)
        );
    }
    if has_parallel_effects {
        let _ = writeln!(
            xml,
            "        <bpmn:flowNodeRef>gw_eff_join</bpmn:flowNodeRef>"
        );
    }
    let _ = writeln!(xml, "      </bpmn:lane>");
    let _ = writeln!(xml, "    </bpmn:laneSet>");
    for (id, label, kind, _) in &g.nodes {
        let tag = match kind.as_str() {
            "start_event" => "bpmn:startEvent",
            "end_event" => "bpmn:endEvent",
            "xor_gateway" => "bpmn:exclusiveGateway",
            "and_gateway" => "bpmn:parallelGateway",
            _ => "bpmn:task",
        };
        let _ = writeln!(
            xml,
            "    <{} id=\"{}\" name=\"{}\" />",
            tag,
            escape_xml(id),
            escape_xml(label)
        );
    }
    for (idx, (from, to, label, _)) in g.edges.iter().enumerate() {
        let _ = writeln!(
            xml,
            "    <bpmn:sequenceFlow id=\"flow_{}\" name=\"{}\" sourceRef=\"{}\" targetRef=\"{}\" />",
            idx + 1,
            escape_xml(label),
            escape_xml(from),
            escape_xml(to)
        );
    }
    let _ = writeln!(xml, "  </bpmn:process>");
    let _ = writeln!(xml, "</bpmn:definitions>");

    EnterpriseDiagramArtifact {
        id: "bpmn_swimlane".to_string(),
        title: "BPMN 2.0 Cross-Role Swimlane / Activity Diagram".to_string(),
        purpose: "Visualizes cross-role orchestration across Client, API/Entry, Core Design, and Storage/Effects swimlanes with XOR/AND gateway decisions.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "BPMN 2.0 XML".to_string(),
        extra_format_body: xml,
    }
}

// ---------------------------------------------------------------------------
// 3. Full Project Call Graph
// ---------------------------------------------------------------------------

struct CallNodeMeta {
    id: String,
    module: String,
    symbol: String,
    zone: &'static str,
    fan_in: usize,
    fan_out: usize,
    is_recursive: bool,
}

fn build_call_graph(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut symbol_to_id: BTreeMap<String, String> = BTreeMap::new();
    let mut node_meta: BTreeMap<String, CallNodeMeta> = BTreeMap::new();

    for module in &model.modules {
        for func in &module.functions {
            let nid = sanitize_id("fn", &format!("{}_{}", module.name, func.name));
            symbol_to_id
                .entry(func.name.clone())
                .or_insert_with(|| nid.clone());
            node_meta.insert(
                nid.clone(),
                CallNodeMeta {
                    id: nid,
                    module: module.name.clone(),
                    symbol: func.name.clone(),
                    zone: func.zone.short_code(),
                    fan_in: 0,
                    fan_out: 0,
                    is_recursive: false,
                },
            );
        }
        for design in &module.designs {
            let nid = sanitize_id("fn", &format!("{}_{}_step", module.name, design.name));
            let sym = format!("{}::step", design.name);
            symbol_to_id
                .entry(design.name.clone())
                .or_insert_with(|| nid.clone());
            node_meta.insert(
                nid.clone(),
                CallNodeMeta {
                    id: nid,
                    module: module.name.clone(),
                    symbol: sym,
                    zone: "ZoneA",
                    fan_in: 0,
                    fan_out: 0,
                    is_recursive: false,
                },
            );
        }
    }

    let mut raw_edges: BTreeSet<(String, String, String, bool)> = BTreeSet::new();

    if node_meta.is_empty() {
        let nodes = [
            ("fn_entry_handle", "entry", "handle_request", "ZoneB"),
            ("fn_core_apply", "core", "apply_transition", "ZoneA"),
            ("fn_eff_persist", "effects", "Db.commit", "ZoneB"),
        ];
        for (id, module, sym, zone) in nodes {
            node_meta.insert(
                id.to_string(),
                CallNodeMeta {
                    id: id.to_string(),
                    module: module.to_string(),
                    symbol: sym.to_string(),
                    zone,
                    fan_in: 0,
                    fan_out: 0,
                    is_recursive: false,
                },
            );
        }
        raw_edges.insert((
            "fn_entry_handle".to_string(),
            "fn_core_apply".to_string(),
            "calls".to_string(),
            false,
        ));
        raw_edges.insert((
            "fn_core_apply".to_string(),
            "fn_eff_persist".to_string(),
            "effect".to_string(),
            false,
        ));
    } else {
        for module in &model.modules {
            for func in &module.functions {
                let caller_id = sanitize_id("fn", &format!("{}_{}", module.name, func.name));
                for callee in &func.calls {
                    if let Some(target_id) = symbol_to_id.get(callee) {
                        let is_self = target_id == &caller_id;
                        if is_self && let Some(meta) = node_meta.get_mut(&caller_id) {
                            meta.is_recursive = true;
                        }
                        raw_edges.insert((
                            caller_id.clone(),
                            target_id.clone(),
                            if is_self {
                                "recursive".to_string()
                            } else {
                                "calls".to_string()
                            },
                            is_self,
                        ));
                    }
                }
                for (qual, method) in &func.qualified_calls {
                    let norm_port = normalize_effect_port(qual);
                    if matches!(
                        norm_port.as_str(),
                        "Db" | "Http" | "Queue" | "Cache" | "Vault" | "Clock" | "Audit"
                    ) {
                        let eff_id = sanitize_id("port", &format!("{}_{}", norm_port, method));
                        node_meta
                            .entry(eff_id.clone())
                            .or_insert_with(|| CallNodeMeta {
                                id: eff_id.clone(),
                                module: format!("effect::{norm_port}"),
                                symbol: format!("{norm_port}.{method}"),
                                zone: "ZoneB",
                                fan_in: 0,
                                fan_out: 0,
                                is_recursive: false,
                            });
                        raw_edges.insert((
                            caller_id.clone(),
                            eff_id,
                            format!("effect:{norm_port}"),
                            false,
                        ));
                    } else if let Some(target_id) = symbol_to_id.get(method) {
                        let is_self = target_id == &caller_id;
                        raw_edges.insert((
                            caller_id.clone(),
                            target_id.clone(),
                            format!("{qual}.{method}"),
                            is_self,
                        ));
                    }
                }
            }
        }
    }

    for (from, to, _, _) in &raw_edges {
        if let Some(m) = node_meta.get_mut(from) {
            m.fan_out += 1;
        }
        if let Some(m) = node_meta.get_mut(to) {
            m.fan_in += 1;
        }
    }

    let mut g = GraphBuilder::default();
    let mut by_module: BTreeMap<String, Vec<&CallNodeMeta>> = BTreeMap::new();
    for meta in node_meta.values() {
        let label = format!("{} [in:{} out:{}]", meta.symbol, meta.fan_in, meta.fan_out);
        let sublabel = format!(
            "{} | {} | in={} out={}",
            meta.module, meta.zone, meta.fan_in, meta.fan_out
        );
        let group = if meta.is_recursive {
            "fault"
        } else if meta.module.starts_with("effect::") {
            "effect"
        } else if meta.fan_in == 0 && meta.fan_out > 0 {
            "entry"
        } else {
            "core"
        };
        g.add_node(&meta.id, &label, &sublabel, group);
        by_module.entry(meta.module.clone()).or_default().push(meta);
    }
    for (from, to, label, dashed) in &raw_edges {
        g.add_edge(from, to, label, *dashed);
    }

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart LR");
    for (mod_name, items) in &by_module {
        let sg_id = sanitize_id("mod", mod_name);
        let _ = writeln!(
            mermaid,
            "  subgraph {}[\"{}\"]",
            sg_id,
            escape_mermaid(mod_name)
        );
        for meta in items {
            let label = format!(
                "{} (in:{} / out:{})",
                meta.symbol, meta.fan_in, meta.fan_out
            );
            let _ = writeln!(mermaid, "    {}[\"{}\"]", meta.id, escape_mermaid(&label));
        }
        let _ = writeln!(mermaid, "  end");
    }
    for (from, to, label, dashed) in &g.edges {
        let arrow = if *dashed { "-.->" } else { "-->" };
        let _ = writeln!(
            mermaid,
            "  {} {}|\"{}\"| {}",
            from,
            arrow,
            escape_mermaid(label),
            to
        );
    }

    // DOT
    let mut dot = String::new();
    let _ = writeln!(dot, "digraph call_graph {{");
    let _ = writeln!(dot, "  rankdir=LR;");
    let _ = writeln!(
        dot,
        "  node [fontname=\"Helvetica\", fontsize=10, shape=box, style=rounded];"
    );
    for (mod_name, items) in &by_module {
        let cl_id = sanitize_id("cluster_mod", mod_name);
        let _ = writeln!(
            dot,
            "  subgraph {} {{ label=\"{}\";",
            cl_id,
            escape_dot(mod_name)
        );
        for meta in items {
            let label = format!(
                "{}\\nin:{} | out:{} | {}",
                meta.symbol, meta.fan_in, meta.fan_out, meta.zone
            );
            let _ = writeln!(dot, "    {} [label=\"{}\"];", meta.id, escape_dot(&label));
        }
        let _ = writeln!(dot, "  }}");
    }
    for (from, to, label, dashed) in &g.edges {
        let style = if *dashed { ", style=dashed" } else { "" };
        let _ = writeln!(
            dot,
            "  {} -> {} [label=\"{}\"{}];",
            from,
            to,
            escape_dot(label),
            style
        );
    }
    let _ = writeln!(dot, "}}");

    // Extra Format: Call Graph Metrics CSV
    let mut csv = String::new();
    let _ = writeln!(
        csv,
        "node_id,module,symbol,zone,fan_in,fan_out,is_entry,is_leaf,is_recursive"
    );
    for meta in node_meta.values() {
        let is_entry = meta.fan_in == 0 && meta.fan_out > 0;
        let is_leaf = meta.fan_out == 0;
        let _ = writeln!(
            csv,
            "{},{},{},{},{},{},{},{},{}",
            escape_csv(&meta.id),
            escape_csv(&meta.module),
            escape_csv(&meta.symbol),
            escape_csv(meta.zone),
            meta.fan_in,
            meta.fan_out,
            is_entry,
            is_leaf,
            meta.is_recursive
        );
    }

    EnterpriseDiagramArtifact {
        id: "call_graph".to_string(),
        title: "Full Project Call Graph".to_string(),
        purpose: "Maps caller-to-callee invocation topology across modules and effect ports with exact fan-in and fan-out annotations.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "Call Graph Metrics CSV".to_string(),
        extra_format_body: csv,
    }
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_enterprise_files() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(
            "src/api_gateway.gift".to_string(),
            r#"
module api_gateway
import ledger_core
effect Http
effect Cache

pub entry fn handle_transfer(req: TransferReq) -> Result<Receipt, ApiErr> ![Http, Cache] {
    let cached = Cache.get(req.idempotency_key);
    let res = apply_transfer(req);
    let _ = Http.post("/webhooks/settled", res);
    Ok(res)
}
"#
            .to_string(),
        );
        files.insert(
            "src/ledger_core.gift".to_string(),
            r#"
module ledger_core
effect Db
effect Queue
effect Vault

record AccountBalance {
    account_id: String,
    balance_cents: u64,
}

view AccountBalanceView {
    account_id: String,
    available: u64,
}

design TransferBook {
    state Pending
    state Settled
    state Failed
    command SubmitTransfer
    event TransferSettled
    event TransferRejected
    invariant balance_cents >= 0
    guard amount <= available_balance
}

pub fn apply_transfer(req: TransferReq) -> Receipt ![Db, Queue] {
    let next = checked_add_balance(req.amount);
    let _ = Db.commit(next);
    let _ = Queue.publish("transfer.settled", next);
    Receipt::ok()
}

fn checked_add_balance(amount: u64) -> u64 {
    if amount == 0 {
        return 0;
    }
    checked_add_balance(amount - 1)
}

pub policy fn policy_audit_settlement(evt: TransferSettled) ![Vault] {
    let timeout_ms = 5000;
    let retry_quorum = 3;
    let _ = Vault.sign(evt);
}
"#
            .to_string(),
        );
        files
    }

    #[test]
    fn generates_all_six_diagrams_in_deterministic_order() {
        let files = sample_enterprise_files();
        let first = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let second = generate_enterprise_extra_diagrams("AuroraPay", &files);

        assert_eq!(first, second, "output must be 100% deterministic");
        assert_eq!(first.len(), 6);

        let ids: Vec<&str> = first.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "dfd_data_flow",
                "bpmn_swimlane",
                "call_graph",
                "fault_tree_fta",
                "event_storming",
                "component_mesh",
            ]
        );
    }

    #[test]
    fn all_diagrams_have_valid_graph_integrity_and_formats() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);

        for diag in &diagrams {
            assert!(!diag.title.is_empty(), "missing title for {}", diag.id);
            assert!(!diag.purpose.is_empty(), "missing purpose for {}", diag.id);
            assert!(!diag.nodes.is_empty(), "no nodes for {}", diag.id);
            assert!(!diag.edges.is_empty(), "no edges for {}", diag.id);
            assert!(
                diag.mermaid.starts_with("flowchart "),
                "invalid mermaid header for {}",
                diag.id
            );
            assert!(
                diag.dot.starts_with("digraph "),
                "invalid dot header for {}",
                diag.id
            );
            assert!(
                !diag.extra_format_name.is_empty(),
                "missing extra format name for {}",
                diag.id
            );
            assert!(
                !diag.extra_format_body.is_empty(),
                "missing extra format body for {}",
                diag.id
            );

            let mut seen = BTreeSet::new();
            for (nid, label, _, _) in &diag.nodes {
                assert!(!nid.is_empty());
                assert!(!label.is_empty());
                assert!(
                    seen.insert(nid.clone()),
                    "duplicate node id {} in {}",
                    nid,
                    diag.id
                );
            }
            for (from, to, _, _) in &diag.edges {
                assert!(
                    seen.contains(from),
                    "dangling edge source {} in {}",
                    from,
                    diag.id
                );
                assert!(
                    seen.contains(to),
                    "dangling edge target {} in {}",
                    to,
                    diag.id
                );
            }
        }
    }

    #[test]
    fn dfd_contains_external_entities_processes_stores_and_boundaries() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let dfd = &diagrams[0];
        assert_eq!(dfd.id, "dfd_data_flow");
        assert!(dfd.mermaid.contains("Trust Boundary: Zone A Pure Core"));
        assert!(
            dfd.mermaid
                .contains("Trust Boundary: Zone B Effects & Data Stores")
        );
        assert!(dfd.dot.contains("cluster_zone_a_core"));
        assert!(dfd.extra_format_body.contains("\"crosses_trust_boundary\""));
        assert!(dfd.nodes.iter().any(|(_, _, k, _)| k == "external_entity"));
        assert!(dfd.nodes.iter().any(|(_, _, k, _)| k == "data_store"));
    }

    #[test]
    fn bpmn_contains_four_swimlanes_and_gateways() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let bpmn = &diagrams[1];
        assert_eq!(bpmn.id, "bpmn_swimlane");
        assert!(bpmn.mermaid.contains("Lane: Client"));
        assert!(bpmn.mermaid.contains("Lane: API/Entry"));
        assert!(bpmn.mermaid.contains("Lane: Core Design"));
        assert!(bpmn.mermaid.contains("Lane: Storage/Effects"));
        assert!(bpmn.nodes.iter().any(|(_, _, k, _)| k == "xor_gateway"));
        assert!(bpmn.nodes.iter().any(|(_, _, k, _)| k == "and_gateway"));
        assert!(bpmn.extra_format_body.contains("<bpmn:definitions"));
        assert!(bpmn.extra_format_body.contains("<bpmn:laneSet"));
    }

    #[test]
    fn call_graph_computes_fan_in_fan_out_and_recursion() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let cg = &diagrams[2];
        assert_eq!(cg.id, "call_graph");
        assert!(
            cg.nodes
                .iter()
                .any(|(_, label, _, _)| label.contains("apply_transfer") && label.contains("in:1"))
        );
        assert!(
            cg.edges
                .iter()
                .any(|(_, _, label, dashed)| label == "recursive" && *dashed)
        );
        assert!(
            cg.extra_format_body
                .contains("node_id,module,symbol,zone,fan_in,fan_out")
        );
    }

    #[test]
    fn fta_includes_or_and_gates_basic_events_and_cut_sets() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let fta = &diagrams[3];
        assert_eq!(fta.id, "fault_tree_fta");
        assert!(fta.nodes.iter().any(|(_, _, k, _)| k == "or_gate"));
        assert!(fta.nodes.iter().any(|(_, _, k, _)| k == "and_gate"));
        assert!(fta.nodes.iter().any(|(id, _, _, _)| id == "be_overflow"));
        assert!(
            fta.nodes
                .iter()
                .any(|(id, _, _, _)| id == "be_guard_violation")
        );
        assert!(
            fta.nodes
                .iter()
                .any(|(id, _, _, _)| id == "be_network_partition")
        );
        assert!(fta.nodes.iter().any(|(id, _, _, _)| id == "be_timeout"));
        assert!(fta.extra_format_body.contains("\"minimal_cut_sets\""));
        assert!(fta.extra_format_body.contains("be_network_partition"));
    }

    #[test]
    fn event_storming_covers_full_sticky_chain() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let es = &diagrams[4];
        assert_eq!(es.id, "event_storming");
        for kind in [
            "command",
            "aggregate",
            "domain_event",
            "policy",
            "read_model",
        ] {
            assert!(
                es.nodes.iter().any(|(_, _, k, _)| k == kind),
                "missing sticky kind {}",
                kind
            );
        }
        assert!(es.mermaid.contains("SubmitTransfer"));
        assert!(es.mermaid.contains("TransferSettled"));
        assert!(es.mermaid.contains("AccountBalanceView"));
    }

    #[test]
    fn component_mesh_includes_all_four_effect_ports_and_protocols() {
        let files = sample_enterprise_files();
        let diagrams = generate_enterprise_extra_diagrams("AuroraPay", &files);
        let mesh = &diagrams[5];
        assert_eq!(mesh.id, "component_mesh");
        for port in ["Db", "Http", "Queue", "Cache"] {
            assert!(
                mesh.nodes
                    .iter()
                    .any(|(_, label, _, _)| label.contains(port)),
                "missing effect port {}",
                port
            );
        }
        assert!(mesh.extra_format_body.contains("kind: ServiceMeshTopology"));
        assert!(mesh.extra_format_body.contains("SQL / TLS 1.3"));
        assert!(mesh.extra_format_body.contains("HTTPS / mTLS"));
        assert!(mesh.extra_format_body.contains("AMQP / Outbox"));
        assert!(mesh.extra_format_body.contains("RESP / TLS"));
    }

    #[test]
    fn empty_workspace_produces_valid_baseline_diagrams() {
        let empty = BTreeMap::new();
        let diagrams = generate_enterprise_extra_diagrams("   ", &empty);
        assert_eq!(diagrams.len(), 6);
        for diag in &diagrams {
            assert!(!diag.nodes.is_empty());
            assert!(!diag.edges.is_empty());
            assert!(diag.mermaid.contains("flowchart "));
            assert!(diag.dot.contains("digraph "));
        }
    }

    #[test]
    fn special_characters_are_safely_escaped() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/edge-case.gift".to_string(),
            "design \"Quoted\" {\n  invariant a < b && c > d\n}\n".to_string(),
        );
        let diagrams = generate_enterprise_extra_diagrams("Proj <A&B>", &files);
        assert_eq!(diagrams.len(), 6);
        let bpmn = &diagrams[1];
        assert!(bpmn.extra_format_body.contains("&lt;A&amp;B&gt;"));
    }
}
