//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 18 — Explicit Macro-Architecture Skeleton Emitter (HIR-09).
//!
//! Emits deterministic, zero-panic Rust 2024 architectural skeletons for explicitly
//! declared macro-architectures (`CrudDirect`, `EventSourcing`, `Cqrs`, `Saga`).
//! Enforces HIR-09: when `declared` is `None` and
//! `Rust0ArchitectureLimits::forbid_silent_macro_architecture_guess` is `true`,
//! emission fails with `E-ARCH-HIR09-EXPLICIT-REQUIRED` instead of guessing.

use crate::workspace_manifest::Rust0ArchitectureLimits;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Explicitly declared macro-architecture pattern for a Gift domain module (HIR-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplicitMacroArchitecture {
    CrudDirect,
    EventSourcing,
    Cqrs,
    Saga,
}

/// Idempotency-kind lattice for Saga workflow steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IdempotencyKind {
    StrictlyIdempotent,
    IdempotentWithKey,
    NonIdempotentRequiresCompensation,
    IrreversibleHaltOnly,
}

/// Directed Saga step node participating in compensation-DAG verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SagaStepNode {
    pub name: String,
    pub depends_on: Vec<String>,
    pub idempotency: IdempotencyKind,
    pub compensation_action: Option<String>,
}

/// Input specification for emitting a macro-architecture Rust-0 skeleton.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroArchSpec {
    pub domain_name: String,
    pub declared: Option<ExplicitMacroArchitecture>,
    pub events_or_steps: Vec<String>,
    pub query_fields: Vec<(String, String)>,
}

/// Verifies a Saga step dependency DAG using Kahn's `O(V + E)` topological sort and
/// idempotency-kind lattice completeness, returning the exact reverse-topological
/// compensation execution order.
///
/// # Errors
/// - `E-ARCH-SAGA-EMPTY`: `steps` is empty.
/// - `E-ARCH-SAGA-INVALID-STEP` / `E-ARCH-SAGA-DUP-STEP`: invalid or duplicate step name.
/// - `E-ARCH-SAGA-MISSING-COMPENSATION` / `E-ARCH-SAGA-INVALID-COMPENSATION`:
///   a `NonIdempotentRequiresCompensation` step lacks a valid `compensation_action`,
///   or a declared `compensation_action` is not a valid identifier.
/// - `E-ARCH-SAGA-UNKNOWN-DEP`: `depends_on` references an undeclared step.
/// - `E-ARCH-SAGA-CYCLE`: dependency graph contains a self-loop or cycle.
pub fn verify_saga_compensation_dag_kahn(steps: &[SagaStepNode]) -> Result<Vec<String>, String> {
    if steps.is_empty() {
        return Err("E-ARCH-SAGA-EMPTY: saga DAG must contain at least one step".to_string());
    }

    let mut decl_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (idx, node) in steps.iter().enumerate() {
        let name = node.name.trim();
        if !is_valid_ident(name) {
            return Err(format!(
                "E-ARCH-SAGA-INVALID-STEP: invalid saga step identifier `{}`",
                node.name
            ));
        }
        if decl_index.insert(name.to_owned(), idx).is_some() {
            return Err(format!(
                "E-ARCH-SAGA-DUP-STEP: duplicate saga step `{name}`"
            ));
        }

        match node.idempotency {
            IdempotencyKind::NonIdempotentRequiresCompensation => {
                let Some(action) = node.compensation_action.as_deref() else {
                    return Err(format!(
                        "E-ARCH-SAGA-MISSING-COMPENSATION: non-idempotent saga step `{name}` requires an explicit compensation_action"
                    ));
                };
                let trimmed = action.trim();
                if !is_valid_ident(trimmed) {
                    return Err(format!(
                        "E-ARCH-SAGA-INVALID-COMPENSATION: invalid compensation_action `{action}` for step `{name}`"
                    ));
                }
            }
            IdempotencyKind::StrictlyIdempotent
            | IdempotencyKind::IdempotentWithKey
            | IdempotencyKind::IrreversibleHaltOnly => {
                if let Some(action) = node.compensation_action.as_deref() {
                    let trimmed = action.trim();
                    if !is_valid_ident(trimmed) {
                        return Err(format!(
                            "E-ARCH-SAGA-INVALID-COMPENSATION: invalid compensation_action `{action}` for step `{name}`"
                        ));
                    }
                }
            }
        }

        in_degree.insert(name.to_owned(), 0);
        dependents.insert(name.to_owned(), BTreeSet::new());
    }

    for node in steps {
        let name = node.name.trim();
        for raw_dep in &node.depends_on {
            let dep = raw_dep.trim();
            if dep == name {
                return Err(format!(
                    "E-ARCH-SAGA-CYCLE: self-dependency detected on saga step `{name}`"
                ));
            }
            if !decl_index.contains_key(dep) {
                return Err(format!(
                    "E-ARCH-SAGA-UNKNOWN-DEP: saga step `{name}` depends on unknown step `{dep}`"
                ));
            }
            if let Some(children) = dependents.get_mut(dep)
                && children.insert(name.to_owned())
                && let Some(deg) = in_degree.get_mut(name)
            {
                *deg = deg.saturating_add(1);
            }
        }
    }

    let mut ready: BTreeSet<(usize, String)> = BTreeSet::new();
    for (name, &deg) in &in_degree {
        if deg == 0
            && let Some(&idx) = decl_index.get(name)
        {
            ready.insert((idx, name.clone()));
        }
    }

    let mut forward_order: Vec<String> = Vec::with_capacity(steps.len());
    while let Some((_, current)) = ready.pop_first() {
        forward_order.push(current.clone());
        if let Some(children) = dependents.get(&current) {
            for child in children {
                if let Some(deg) = in_degree.get_mut(child) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0
                        && let Some(&child_idx) = decl_index.get(child)
                    {
                        ready.insert((child_idx, child.clone()));
                    }
                }
            }
        }
    }

    if forward_order.len() != steps.len() {
        let cyclic: Vec<String> = in_degree
            .into_iter()
            .filter_map(|(name, deg)| (deg > 0).then_some(name))
            .collect();
        return Err(format!(
            "E-ARCH-SAGA-CYCLE: cycle detected in saga compensation DAG involving [{}]",
            cyclic.join(", ")
        ));
    }

    forward_order.reverse();
    Ok(forward_order)
}

fn is_rust_keyword(ident: &str) -> bool {
    matches!(
        ident,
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
    )
}

fn is_valid_ident(ident: &str) -> bool {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_') && !is_rust_keyword(ident)
}

fn to_pascal_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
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
    out
}

fn to_snake_ident(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len() + 4);
    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                let prev = chars[idx - 1];
                let next_lower = chars.get(idx + 1).is_some_and(|c| c.is_ascii_lowercase());
                if (prev.is_ascii_lowercase()
                    || prev.is_ascii_digit()
                    || (prev.is_ascii_uppercase() && next_lower))
                    && !out.ends_with('_')
                {
                    out.push('_');
                }
            }
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn validate_and_normalize_variants(
    raw_items: &[String],
    defaults: &[&str],
    kind: &str,
) -> Result<Vec<String>, String> {
    let source: Vec<String> = if raw_items.is_empty() {
        defaults.iter().map(|s| (*s).to_owned()).collect()
    } else {
        raw_items.to_vec()
    };

    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut variants = Vec::with_capacity(source.len());
    for item in source {
        let pascal = to_pascal_ident(item.trim());
        if !is_valid_ident(&pascal) {
            return Err(format!(
                "E-ARCH-INVALID-VARIANT: invalid {kind} identifier `{item}`"
            ));
        }
        if !seen.insert(pascal.clone()) {
            return Err(format!(
                "E-ARCH-DUP-VARIANT: duplicate {kind} identifier `{pascal}`"
            ));
        }
        variants.push(pascal);
    }
    Ok(variants)
}

fn validate_query_fields(raw_fields: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut fields = Vec::with_capacity(raw_fields.len());
    for (fname, fty) in raw_fields {
        let trimmed_name = fname.trim();
        let trimmed_ty = fty.trim();
        if !is_valid_ident(trimmed_name) {
            return Err(format!(
                "E-ARCH-INVALID-FIELD: invalid field identifier `{fname}`"
            ));
        }
        if trimmed_ty.is_empty() {
            return Err(format!(
                "E-ARCH-INVALID-FIELD-TYPE: empty type for field `{trimmed_name}`"
            ));
        }
        if !seen.insert(trimmed_name.to_owned()) {
            return Err(format!(
                "E-ARCH-DUP-FIELD: duplicate field `{trimmed_name}`"
            ));
        }
        fields.push((trimmed_name.to_owned(), trimmed_ty.to_owned()));
    }
    Ok(fields)
}

/// Emits a deterministic Rust 2024 macro-architecture skeleton for `spec`.
///
/// Enforces HIR-09: if `spec.declared` is `None` and
/// `limits.forbid_silent_macro_architecture_guess` is `true`, returns
/// `E-ARCH-HIR09-EXPLICIT-REQUIRED`.
pub fn emit_macro_architecture_skeleton(
    spec: &MacroArchSpec,
    limits: &Rust0ArchitectureLimits,
) -> Result<String, String> {
    let arch = match spec.declared {
        Some(declared) => declared,
        None if limits.forbid_silent_macro_architecture_guess => {
            return Err(
                "E-ARCH-HIR09-EXPLICIT-REQUIRED: macro architecture (CRUD/EventSourcing/CQRS/Saga) must be explicitly declared; silent guessing is forbidden"
                    .to_string(),
            );
        }
        None => ExplicitMacroArchitecture::CrudDirect,
    };

    let domain_pascal = to_pascal_ident(spec.domain_name.trim());
    if !is_valid_ident(&domain_pascal) {
        return Err(format!(
            "E-ARCH-INVALID-DOMAIN: invalid domain name `{}`",
            spec.domain_name
        ));
    }
    let domain_snake = to_snake_ident(&domain_pascal);
    let query_fields = validate_query_fields(&spec.query_fields)?;

    match arch {
        ExplicitMacroArchitecture::CrudDirect => {
            emit_crud_direct(&domain_pascal, &domain_snake, &query_fields)
        }
        ExplicitMacroArchitecture::EventSourcing => {
            let events =
                validate_and_normalize_variants(&spec.events_or_steps, &["Initialized"], "event")?;
            emit_event_sourcing(&domain_pascal, &events, &query_fields)
        }
        ExplicitMacroArchitecture::Cqrs => {
            let commands =
                validate_and_normalize_variants(&spec.events_or_steps, &["Update"], "command")?;
            emit_cqrs(&domain_pascal, &commands, &query_fields)
        }
        ExplicitMacroArchitecture::Saga => {
            let steps = validate_and_normalize_variants(
                &spec.events_or_steps,
                &["Reserve", "Commit"],
                "saga step",
            )?;
            emit_saga(&domain_pascal, &domain_snake, &steps)
        }
    }
}

fn emit_crud_direct(
    name: &str,
    name_snake: &str,
    fields: &[(String, String)],
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// @spec(SPEC-M5) Explicit Macro-Architecture: CrudDirect"
    );
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Direct domain entity record for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name}Record {{");
    let _ = writeln!(out, "    pub id: u64,");
    for (fname, fty) in fields {
        if fname != "id" {
            let _ = writeln!(out, "    pub {fname}: {fty},");
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Direct repository boundary for `{name}` state persistence."
    );
    let _ = writeln!(out, "pub trait {name}Repository {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    fn find_by_id(&self, id: u64) -> Option<{name}Record>;"
    );
    let _ = writeln!(
        out,
        "    fn save(&mut self, record: {name}Record) -> Result<(), &'static str>;"
    );
    let _ = writeln!(
        out,
        "    fn delete(&mut self, id: u64) -> Result<(), &'static str>;"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Explicit domain state mutation boundary for `{name}`."
    );
    let _ = writeln!(
        out,
        "pub fn mutate_{name_snake}<R: {name}Repository>(repo: &mut R, record: {name}Record) -> Result<(), &'static str> {{"
    );
    let _ = writeln!(out, "    repo.save(record)");
    let _ = writeln!(out, "}}");
    Ok(out)
}

fn emit_event_sourcing(
    name: &str,
    events: &[String],
    fields: &[(String, String)],
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// @spec(SPEC-M5) Explicit Macro-Architecture: EventSourcing"
    );
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Immutable domain event log entries for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}Event {{");
    for ev in events {
        let _ = writeln!(out, "    {ev},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Deterministic materialized snapshot for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq, Default)]");
    let _ = writeln!(out, "pub struct {name}Snapshot {{");
    let _ = writeln!(out, "    pub version: u64,");
    let _ = writeln!(out, "    pub last_event_tag: u64,");
    for (fname, fty) in fields {
        if fname != "version" && fname != "last_event_tag" {
            let _ = writeln!(out, "    pub {fname}: {fty},");
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name}Snapshot {{");
    let _ = writeln!(
        out,
        "    /// Pure deterministic state transition applying one `{name}Event`."
    );
    let _ = writeln!(out, "    pub fn apply(&mut self, event: &{name}Event) {{");
    let _ = writeln!(
        out,
        "        self.version = self.version.saturating_add(1);"
    );
    let _ = writeln!(out, "        self.last_event_tag = match event {{");
    for (idx, ev) in events.iter().enumerate() {
        let tag = idx + 1;
        let _ = writeln!(out, "            {name}Event::{ev} => {tag}_u64,");
    }
    let _ = writeln!(out, "        }};");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Deterministically folds an ordered slice of `{name}Event` values onto `snapshot`."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub fn replay_events(mut snapshot: {name}Snapshot, events: &[{name}Event]) -> {name}Snapshot {{"
    );
    let _ = writeln!(out, "    for event in events {{");
    let _ = writeln!(out, "        snapshot.apply(event);");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    snapshot");
    let _ = writeln!(out, "}}");
    Ok(out)
}

fn emit_cqrs(
    name: &str,
    commands: &[String],
    fields: &[(String, String)],
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(out, "// @spec(SPEC-M5) Explicit Macro-Architecture: Cqrs");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Write-side command surface for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}Command {{");
    for cmd in commands {
        let _ = writeln!(out, "    {cmd},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Separated write-model state for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq, Default)]");
    let _ = writeln!(out, "pub struct {name}WriteModel {{");
    let _ = writeln!(out, "    pub version: u64,");
    for (fname, fty) in fields {
        if fname != "version" {
            let _ = writeln!(out, "    pub {fname}: {fty},");
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name}WriteModel {{");
    let _ = writeln!(
        out,
        "    pub fn handle_command(&mut self, command: &{name}Command) -> Result<(), &'static str> {{"
    );
    let _ = writeln!(out, "        match command {{");
    for cmd in commands {
        let _ = writeln!(
            out,
            "            {name}Command::{cmd} => {{ self.version = self.version.saturating_add(1); Ok(()) }}"
        );
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Immutable read-side query projection for `{name}`."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name}QueryView {{");
    let _ = writeln!(out, "    pub version: u64,");
    for (fname, fty) in fields {
        if fname != "version" {
            let _ = writeln!(out, "    pub {fname}: {fty},");
        }
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Pure projection from `{name}WriteModel` into immutable `{name}QueryView`."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub fn project_view(model: &{name}WriteModel) -> {name}QueryView {{"
    );
    let _ = writeln!(out, "    {name}QueryView {{");
    let _ = writeln!(out, "        version: model.version,");
    for (fname, _) in fields {
        if fname != "version" {
            let _ = writeln!(out, "        {fname}: Clone::clone(&model.{fname}),");
        }
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    Ok(out)
}

fn emit_saga(name: &str, name_snake: &str, steps: &[String]) -> Result<String, String> {
    let mut dag_nodes: Vec<SagaStepNode> = Vec::with_capacity(steps.len());
    for (idx, step) in steps.iter().enumerate() {
        let depends_on = if idx == 0 {
            Vec::new()
        } else {
            vec![steps[idx - 1].clone()]
        };
        let comp_fn = format!("compensate_{}", to_snake_ident(step));
        dag_nodes.push(SagaStepNode {
            name: step.clone(),
            depends_on,
            idempotency: IdempotencyKind::NonIdempotentRequiresCompensation,
            compensation_action: Some(comp_fn),
        });
    }
    let compensation_order = verify_saga_compensation_dag_kahn(&dag_nodes)?;

    let mut out = String::new();
    let _ = writeln!(out, "// @spec(SPEC-M5) Explicit Macro-Architecture: Saga");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "/// Ordered saga workflow steps for `{name}`.");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum {name}SagaStep {{");
    for step in steps {
        let _ = writeln!(out, "    {step},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Kahn-verified reverse-topological compensation order for `{name}`."
    );
    let _ = writeln!(
        out,
        "pub const {upper}_COMPENSATION_ORDER: &[{name}SagaStep] = &[",
        upper = name_snake.to_ascii_uppercase(),
    );
    for comp_step in &compensation_order {
        let _ = writeln!(out, "    {name}SagaStep::{comp_step},");
    }
    let _ = writeln!(out, "];");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Deterministic idempotency key wrapper guarding duplicate `{name}` saga execution."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]");
    let _ = writeln!(out, "pub struct {name}IdempotencyKey(pub u64);");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {name}IdempotencyKey {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(raw: u64) -> Self {{");
    let _ = writeln!(out, "        Self(raw)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn as_u64(self) -> u64 {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// 4-state recovery algebra (`Ok < Fail < Cancel < Halt`)."
    );
    let _ = writeln!(
        out,
        "/// RECOVERY LAW INVARIANT: ZERO auto-retry on `Outcome4::Halt` (or `Outcome4::Cancel`);"
    );
    let _ = writeln!(out, "/// only `Outcome4::Fail` may trigger bounded retry.");
    let _ = writeln!(out, "#[repr(u8)]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub enum Outcome4 {{");
    let _ = writeln!(out, "    Ok = 0,");
    let _ = writeln!(out, "    Fail = 1,");
    let _ = writeln!(out, "    Cancel = 2,");
    let _ = writeln!(out, "    Halt = 3,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl Outcome4 {{");
    let _ = writeln!(
        out,
        "    /// Returns `true` strictly for `Outcome4::Fail`; `Outcome4::Halt` and `Outcome4::Cancel` forbid auto-retry."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn allows_auto_retry(self) -> bool {{");
    let _ = writeln!(out, "        matches!(self, Self::Fail)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Transactional Outbox envelope recording durable saga step transitions for `{name}`."
    );
    let _ = writeln!(out, "#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    let _ = writeln!(out, "pub struct {name}OutboxEnvelope {{");
    let _ = writeln!(out, "    pub idempotency_key: {name}IdempotencyKey,");
    let _ = writeln!(out, "    pub step: {name}SagaStep,");
    let _ = writeln!(out, "    pub outcome: Outcome4,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Saga coordinator with explicit forward execution, compensation dispatch, and outbox persistence."
    );
    let _ = writeln!(out, "pub trait {name}SagaCoordinator {{");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    fn execute_step(&mut self, key: {name}IdempotencyKey, step: {name}SagaStep) -> Outcome4;"
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    fn compensate_step(&mut self, key: {name}IdempotencyKey, step: {name}SagaStep) -> Outcome4;"
    );
    let _ = writeln!(
        out,
        "    fn record_outbox(&mut self, envelope: {name}OutboxEnvelope);"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Executes `{name}` saga steps with explicit reverse compensation and zero auto-retry on `Outcome4::Halt`."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub fn run_{name_snake}_saga<C: {name}SagaCoordinator>(coordinator: &mut C, key: {name}IdempotencyKey, steps: &[{name}SagaStep]) -> Outcome4 {{"
    );
    let _ = writeln!(out, "    for (idx, &step) in steps.iter().enumerate() {{");
    let _ = writeln!(
        out,
        "        let outcome = coordinator.execute_step(key, step);"
    );
    let _ = writeln!(
        out,
        "        coordinator.record_outbox({name}OutboxEnvelope {{ idempotency_key: key, step, outcome }});"
    );
    let _ = writeln!(out, "        match outcome {{");
    let _ = writeln!(out, "            Outcome4::Ok => {{}}");
    let _ = writeln!(out, "            Outcome4::Fail | Outcome4::Cancel => {{");
    let _ = writeln!(
        out,
        "                for &completed in steps[..idx].iter().rev() {{"
    );
    let _ = writeln!(
        out,
        "                    let comp_outcome = coordinator.compensate_step(key, completed);"
    );
    let _ = writeln!(
        out,
        "                    coordinator.record_outbox({name}OutboxEnvelope {{ idempotency_key: key, step: completed, outcome: comp_outcome }});"
    );
    let _ = writeln!(
        out,
        "                    if comp_outcome == Outcome4::Halt {{"
    );
    let _ = writeln!(
        out,
        "                        // ZERO auto-retry on Outcome4::Halt."
    );
    let _ = writeln!(out, "                        return Outcome4::Halt;");
    let _ = writeln!(out, "                    }}");
    let _ = writeln!(out, "                }}");
    let _ = writeln!(out, "                return outcome;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            Outcome4::Halt => {{");
    let _ = writeln!(
        out,
        "                // HARD GUARD: Outcome4::Halt terminates immediately with zero auto-retry."
    );
    let _ = writeln!(out, "                return Outcome4::Halt;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    Outcome4::Ok");
    let _ = writeln!(out, "}}");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_undeclared_macro_architecture_under_hir09() {
        let limits = Rust0ArchitectureLimits {
            forbid_silent_macro_architecture_guess: true,
            ..Rust0ArchitectureLimits::default()
        };
        let spec = MacroArchSpec {
            domain_name: "Order".to_string(),
            declared: None,
            events_or_steps: vec!["Placed".to_string()],
            query_fields: vec![("total".to_string(), "i128".to_string())],
        };
        let err = emit_macro_architecture_skeleton(&spec, &limits)
            .expect_err("HIR-09 must reject silent macro-architecture guessing");
        assert!(err.starts_with("E-ARCH-HIR09-EXPLICIT-REQUIRED:"));
    }

    #[test]
    fn emits_crud_direct_event_sourcing_cqrs_and_saga_skeletons() {
        let limits = Rust0ArchitectureLimits {
            forbid_silent_macro_architecture_guess: true,
            ..Rust0ArchitectureLimits::default()
        };

        let crud = emit_macro_architecture_skeleton(
            &MacroArchSpec {
                domain_name: "Account".to_string(),
                declared: Some(ExplicitMacroArchitecture::CrudDirect),
                events_or_steps: Vec::new(),
                query_fields: vec![("balance".to_string(), "i128".to_string())],
            },
            &limits,
        )
        .expect("crud skeleton");
        assert!(crud.contains("pub trait AccountRepository"));
        assert!(crud.contains("pub fn mutate_account<R: AccountRepository>"));

        let es = emit_macro_architecture_skeleton(
            &MacroArchSpec {
                domain_name: "Ledger".to_string(),
                declared: Some(ExplicitMacroArchitecture::EventSourcing),
                events_or_steps: vec!["Deposited".to_string(), "Withdrawn".to_string()],
                query_fields: vec![("balance".to_string(), "i128".to_string())],
            },
            &limits,
        )
        .expect("event sourcing skeleton");
        assert!(es.contains("pub enum LedgerEvent {"));
        assert!(es.contains("pub struct LedgerSnapshot {"));
        assert!(es.contains("pub fn apply(&mut self, event: &LedgerEvent)"));
        assert!(es.contains(
            "pub fn replay_events(mut snapshot: LedgerSnapshot, events: &[LedgerEvent]) -> LedgerSnapshot"
        ));

        let cqrs = emit_macro_architecture_skeleton(
            &MacroArchSpec {
                domain_name: "Invoice".to_string(),
                declared: Some(ExplicitMacroArchitecture::Cqrs),
                events_or_steps: vec!["Issue".to_string(), "Void".to_string()],
                query_fields: vec![("amount".to_string(), "i128".to_string())],
            },
            &limits,
        )
        .expect("cqrs skeleton");
        assert!(cqrs.contains("pub enum InvoiceCommand {"));
        assert!(cqrs.contains("pub struct InvoiceQueryView {"));
        assert!(
            cqrs.contains("pub fn project_view(model: &InvoiceWriteModel) -> InvoiceQueryView")
        );

        let saga = emit_macro_architecture_skeleton(
            &MacroArchSpec {
                domain_name: "Payment".to_string(),
                declared: Some(ExplicitMacroArchitecture::Saga),
                events_or_steps: vec!["Debit".to_string(), "Credit".to_string()],
                query_fields: Vec::new(),
            },
            &limits,
        )
        .expect("saga skeleton");
        assert!(saga.contains("pub enum PaymentSagaStep {"));
        assert!(saga.contains("pub struct PaymentIdempotencyKey(pub u64);"));
        assert!(saga.contains("pub enum Outcome4 {"));
        assert!(saga.contains("pub struct PaymentOutboxEnvelope {"));
        assert!(saga.contains("pub trait PaymentSagaCoordinator {"));
        assert!(saga.contains("pub const PAYMENT_COMPENSATION_ORDER: &[PaymentSagaStep] = &["));
        assert!(saga.contains("ZERO auto-retry on `Outcome4::Halt`"));
    }

    #[test]
    fn kahn_saga_dag_verifies_diamond_reverse_order_and_idempotency_lattice() {
        let nodes = vec![
            SagaStepNode {
                name: "ReserveStock".to_string(),
                depends_on: Vec::new(),
                idempotency: IdempotencyKind::NonIdempotentRequiresCompensation,
                compensation_action: Some("release_stock".to_string()),
            },
            SagaStepNode {
                name: "AuthorizeCard".to_string(),
                depends_on: vec!["ReserveStock".to_string()],
                idempotency: IdempotencyKind::IdempotentWithKey,
                compensation_action: None,
            },
            SagaStepNode {
                name: "LogAudit".to_string(),
                depends_on: vec!["ReserveStock".to_string()],
                idempotency: IdempotencyKind::StrictlyIdempotent,
                compensation_action: None,
            },
            SagaStepNode {
                name: "CapturePayment".to_string(),
                depends_on: vec!["AuthorizeCard".to_string(), "LogAudit".to_string()],
                idempotency: IdempotencyKind::IrreversibleHaltOnly,
                compensation_action: None,
            },
        ];

        let comp_order = verify_saga_compensation_dag_kahn(&nodes)
            .expect("valid diamond DAG should verify cleanly");
        assert_eq!(
            comp_order,
            vec![
                "CapturePayment",
                "LogAudit",
                "AuthorizeCard",
                "ReserveStock"
            ]
        );
    }

    #[test]
    fn kahn_saga_dag_rejects_cycles_and_missing_non_idempotent_compensation() {
        let cyclic = vec![
            SagaStepNode {
                name: "StepA".to_string(),
                depends_on: vec!["StepB".to_string()],
                idempotency: IdempotencyKind::StrictlyIdempotent,
                compensation_action: None,
            },
            SagaStepNode {
                name: "StepB".to_string(),
                depends_on: vec!["StepA".to_string()],
                idempotency: IdempotencyKind::StrictlyIdempotent,
                compensation_action: None,
            },
        ];
        let cycle_err = verify_saga_compensation_dag_kahn(&cyclic)
            .expect_err("cyclic saga DAG must be rejected");
        assert!(cycle_err.starts_with("E-ARCH-SAGA-CYCLE:"));

        let missing_comp = vec![SagaStepNode {
            name: "DebitLedger".to_string(),
            depends_on: Vec::new(),
            idempotency: IdempotencyKind::NonIdempotentRequiresCompensation,
            compensation_action: None,
        }];
        let comp_err = verify_saga_compensation_dag_kahn(&missing_comp)
            .expect_err("NonIdempotentRequiresCompensation without action must be rejected");
        assert!(comp_err.starts_with("E-ARCH-SAGA-MISSING-COMPENSATION:"));
    }
}
