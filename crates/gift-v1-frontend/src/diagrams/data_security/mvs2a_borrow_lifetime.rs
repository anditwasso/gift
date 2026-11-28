//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::parser::{ParsedProject, clean_ident, split_once_trimmed, strip_keyword_prefix};
use super::{DataSecDiagramArtifact, escape_dot, escape_mermaid, push_line, sanitize_id};

// ============================================================================
// Diagram 3: Ownership & MVS-2A Borrow Lifetime Graph
// ============================================================================

#[derive(Debug, Clone)]
struct ScopeLifetime {
    scope_name: String,
    owners: Vec<String>,
    borrows: Vec<(String, String)>,
    moves: Vec<(String, String)>,
    releases: Vec<String>,
}

fn extract_scope_lifetimes(
    scope_name: &str,
    params: &[(String, String)],
    body_lines: &[String],
) -> ScopeLifetime {
    let mut owners: Vec<String> = Vec::new();
    let mut owner_set: BTreeSet<String> = BTreeSet::new();
    let mut borrows: Vec<(String, String)> = Vec::new();
    let mut moves: Vec<(String, String)> = Vec::new();
    let mut moved_set: BTreeSet<String> = BTreeSet::new();

    for (pname, _) in params {
        if owner_set.insert(pname.clone()) {
            owners.push(pname.clone());
        }
    }

    for line in body_lines {
        let trimmed = line.trim();
        if let Some(rest) =
            strip_keyword_prefix(trimmed, "let").or_else(|| strip_keyword_prefix(trimmed, "var"))
        {
            if let Some((lhs, rhs)) = split_once_trimmed(rest, '=') {
                let var_name = clean_ident(lhs.split(':').next().unwrap_or(lhs));
                if !var_name.is_empty()
                    && !var_name.starts_with('_')
                    && owner_set.insert(var_name.clone())
                {
                    owners.push(var_name.clone());
                }
                for existing in &owners {
                    if existing == &var_name {
                        continue;
                    }
                    if rhs.contains(&format!("&mut {existing}")) {
                        borrows.push((existing.clone(), format!("mut_borrow -> {var_name}")));
                    } else if rhs.contains(&format!("&{existing}"))
                        || rhs.contains(&format!("{existing}."))
                    {
                        borrows.push((existing.clone(), format!("shared_borrow -> {var_name}")));
                    } else if contains_ident(rhs, existing) {
                        if rhs.contains("|>") || rhs.contains('(') {
                            moves.push((existing.clone(), format!("move_into -> {var_name}")));
                            moved_set.insert(existing.clone());
                        } else {
                            borrows.push((existing.clone(), format!("read_borrow -> {var_name}")));
                        }
                    }
                }
            }
            continue;
        }

        if let Some(rest) = strip_keyword_prefix(trimmed, "return") {
            let expr = rest.trim_end_matches(';').trim();
            for existing in &owners {
                if contains_ident(expr, existing) {
                    moves.push((existing.clone(), "return_move".to_string()));
                    moved_set.insert(existing.clone());
                }
            }
            continue;
        }

        // Field or match borrows
        for existing in &owners {
            if trimmed.contains(&format!("&mut {existing}")) {
                borrows.push((existing.clone(), "mut_borrow_stmt".to_string()));
            } else if trimmed.contains(&format!("match {existing}"))
                || trimmed.contains(&format!("{existing}."))
            {
                borrows.push((existing.clone(), "shared_borrow_stmt".to_string()));
            }
        }
    }

    if owners.is_empty() {
        owners.push("frame_root".to_string());
    }

    let releases: Vec<String> = owners
        .iter()
        .filter(|o| !moved_set.contains(*o))
        .cloned()
        .collect();

    ScopeLifetime {
        scope_name: scope_name.to_string(),
        owners,
        borrows,
        moves,
        releases,
    }
}

fn contains_ident(text: &str, ident: &str) -> bool {
    if ident.is_empty() {
        return false;
    }
    let mut start = 0usize;
    while let Some(pos) = text[start..].find(ident) {
        let abs = start + pos;
        let before_ok = abs == 0
            || !text.as_bytes()[abs - 1].is_ascii_alphanumeric()
                && text.as_bytes()[abs - 1] != b'_';
        let after_idx = abs + ident.len();
        let after_ok = after_idx >= text.len()
            || !text.as_bytes()[after_idx].is_ascii_alphanumeric()
                && text.as_bytes()[after_idx] != b'_';
        if before_ok && after_ok {
            return true;
        }
        start = abs + ident.len();
    }
    false
}

pub(super) fn build_mvs2a_borrow_lifetime_diagram(
    project_name: &str,
    parsed: &ParsedProject,
) -> DataSecDiagramArtifact {
    let mut scopes: Vec<ScopeLifetime> = Vec::new();

    for func in &parsed.functions {
        scopes.push(extract_scope_lifetimes(
            &format!("fn_{}", func.name),
            &func.params,
            &func.body_lines,
        ));
    }
    for des in &parsed.designs {
        for ev in &des.events {
            let mut combined_params = des.states.clone();
            combined_params.extend(ev.params.clone());
            scopes.push(extract_scope_lifetimes(
                &format!("design_{}_{}", des.name, ev.name),
                &combined_params,
                &ev.body_lines,
            ));
        }
    }

    if scopes.is_empty() {
        scopes.push(ScopeLifetime {
            scope_name: "fn_baseline".to_string(),
            owners: vec!["state_val".to_string()],
            borrows: vec![(
                "state_val".to_string(),
                "shared_borrow -> reader".to_string(),
            )],
            moves: vec![("state_val".to_string(), "return_move".to_string())],
            releases: vec!["state_val".to_string()],
        });
    }

    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut mmd = String::new();
    let mut dot = String::new();
    let mut trace = String::new();

    push_line(&mut mmd, "flowchart TD");
    push_line(
        &mut dot,
        &format!(
            "digraph mvs2a_borrow_lifetime_{} {{",
            sanitize_id(project_name)
        ),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    push_line(
        &mut trace,
        &format!("# MVS-2A Ownership, Borrow & Release Trace — {project_name}"),
    );

    for scope in &scopes {
        let sc_id = sanitize_id(&scope.scope_name);
        let rel_id = sanitize_id(&format!("{sc_id}_release"));

        push_line(
            &mut mmd,
            &format!(
                "    subgraph {sc_id}[\"{}\"]",
                escape_mermaid(&scope.scope_name)
            ),
        );
        push_line(&mut trace, &format!("\n## Scope: {}", scope.scope_name));

        nodes.push((
            rel_id.clone(),
            format!("Release / Drop ({})", scope.scope_name),
            "release".to_string(),
            format!("scope={}; deterministic_nll_exit=true", scope.scope_name),
        ));
        push_line(
            &mut mmd,
            &format!(
                "        {rel_id}([\"Release ({})\"])",
                escape_mermaid(&scope.scope_name)
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {rel_id} [label=\"Release ({})\", shape=ellipse, fillcolor=\"#e8f8ee\"];",
                escape_dot(&scope.scope_name)
            ),
        );

        for owner in &scope.owners {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            nodes.push((
                own_id.clone(),
                format!("Owner: {owner}"),
                "owner".to_string(),
                format!("scope={}; mvs2a_unique=true", scope.scope_name),
            ));
            push_line(
                &mut mmd,
                &format!("        {own_id}[\"Owner: {}\"]", escape_mermaid(owner)),
            );
            push_line(
                &mut dot,
                &format!(
                    "  {own_id} [label=\"Owner: {}\", fillcolor=\"#eef6ff\"];",
                    escape_dot(owner)
                ),
            );
            push_line(&mut trace, &format!("- OWNER {owner}"));
        }

        for (idx, (owner, detail)) in scope.borrows.iter().enumerate() {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            let bor_id = sanitize_id(&format!("{sc_id}_bor_{owner}_{idx}"));
            nodes.push((
                bor_id.clone(),
                format!("Borrow: {detail}"),
                "borrow".to_string(),
                format!("owner={owner}; scope={}", scope.scope_name),
            ));
            edges.push((own_id.clone(), bor_id.clone(), "borrow".to_string(), false));
            edges.push((
                bor_id.clone(),
                rel_id.clone(),
                "end_borrow".to_string(),
                true,
            ));

            push_line(
                &mut mmd,
                &format!("        {bor_id}[\"Borrow: {}\"]", escape_mermaid(detail)),
            );
            push_line(
                &mut mmd,
                &format!("        {own_id} -->|\"borrow\"| {bor_id}"),
            );
            push_line(
                &mut mmd,
                &format!("        {bor_id} -.->|\"end_borrow\"| {rel_id}"),
            );

            push_line(
                &mut dot,
                &format!(
                    "  {bor_id} [label=\"Borrow: {}\", fillcolor=\"#fff8e6\"];",
                    escape_dot(detail)
                ),
            );
            push_line(
                &mut dot,
                &format!("  {own_id} -> {bor_id} [label=\"borrow\"];"),
            );
            push_line(
                &mut dot,
                &format!("  {bor_id} -> {rel_id} [label=\"end_borrow\", style=dashed];"),
            );
            push_line(
                &mut trace,
                &format!("  - BORROW {owner} -> {detail} -> release"),
            );
        }

        for (idx, (owner, detail)) in scope.moves.iter().enumerate() {
            let own_id = sanitize_id(&format!("{sc_id}_own_{owner}"));
            let mov_id = sanitize_id(&format!("{sc_id}_mov_{owner}_{idx}"));
            nodes.push((
                mov_id.clone(),
                format!("Move: {detail}"),
                "move".to_string(),
                format!("owner={owner}; consumes_binding=true"),
            ));
            edges.push((own_id.clone(), mov_id.clone(), "move".to_string(), true));
            edges.push((
                mov_id.clone(),
                rel_id.clone(),
                "transfer_complete".to_string(),
                false,
            ));

            push_line(
                &mut mmd,
                &format!("        {mov_id}[\"Move: {}\"]", escape_mermaid(detail)),
            );
            push_line(
                &mut mmd,
                &format!("        {own_id} -.->|\"move\"| {mov_id}"),
            );
            push_line(
                &mut mmd,
                &format!("        {mov_id} -->|\"transfer\"| {rel_id}"),
            );

            push_line(
                &mut dot,
                &format!(
                    "  {mov_id} [label=\"Move: {}\", fillcolor=\"#fdecec\"];",
                    escape_dot(detail)
                ),
            );
            push_line(
                &mut dot,
                &format!(
                    "  {own_id} -> {mov_id} [label=\"move\", style=dashed, color=\"#cf222e\"];"
                ),
            );
            push_line(
                &mut dot,
                &format!("  {mov_id} -> {rel_id} [label=\"transfer\"];"),
            );
            push_line(&mut trace, &format!("  - MOVE {owner} -> {detail}"));
        }

        for rel_owner in &scope.releases {
            let own_id = sanitize_id(&format!("{sc_id}_own_{rel_owner}"));
            edges.push((own_id.clone(), rel_id.clone(), "release".to_string(), false));
            push_line(
                &mut mmd,
                &format!("        {own_id} -->|\"release\"| {rel_id}"),
            );
            push_line(
                &mut dot,
                &format!("  {own_id} -> {rel_id} [label=\"release\"];"),
            );
            push_line(&mut trace, &format!("  - RELEASE {rel_owner}"));
        }

        push_line(&mut mmd, "    end");
    }

    push_line(&mut dot, "}");

    DataSecDiagramArtifact {
        id: "mvs2a_borrow_lifetime".to_string(),
        title: format!("Ownership & MVS-2A Borrow Lifetime Graph — {project_name}"),
        purpose: "Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler.".to_string(),
        nodes,
        edges,
        heatmap_bars: Vec::new(),
        redline_val: 0,
        redline_label: String::new(),
        mermaid: mmd,
        dot,
        extra_format_name: "mvs2a_trace".to_string(),
        extra_format_body: trace,
    }
}

