// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)

//! Second half of [`crate::diagrams_enterprise_extra`]: Fault Tree Analysis (FTA),
//! Event Storming, and Component & Service Mesh Interaction Topology synthesizers.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::{
    EnterpriseDiagramArtifact, GraphBuilder, ProjectModel, TrustZone, escape_dot, escape_json,
    escape_mermaid, escape_yaml_str, sanitize_id, truncate_label,
};

// ---------------------------------------------------------------------------
// 4. Fault Tree Analysis (FTA)
// ---------------------------------------------------------------------------

pub(super) fn build_fault_tree_fta(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut g = GraphBuilder::default();

    let top_label = format!("TOP: {} Service / Safety Failure", model.project_name);
    g.add_node("fta_top", &top_label, "top_event", "fault");
    g.add_node("gate_or_root", "OR: Root Failure Gate", "or_gate", "gate");

    // Branch A: Domain & Arithmetic Safety
    g.add_node(
        "ie_domain_safety",
        "IE1: Domain & Arithmetic Safety Fault",
        "intermediate_event",
        "fault",
    );
    g.add_node("gate_or_domain", "OR: Core Safety Gate", "or_gate", "gate");

    let overflow_label = if model.has_overflow_risk {
        "BE1: Arithmetic Overflow / Underflow (Checked Math)"
    } else {
        "BE1: Arithmetic Overflow / Underflow"
    };
    let guard_detail = model
        .all_guards
        .first()
        .or_else(|| model.all_invariants.first())
        .map(|expr| format!("BE2: Guard Violation ({})", truncate_label(expr, 30)))
        .unwrap_or_else(|| "BE2: Guard / Invariant Violation".to_string());

    g.add_node("be_overflow", overflow_label, "basic_event", "fault");
    g.add_node("be_guard_violation", &guard_detail, "basic_event", "fault");

    // Branch B: Distributed & Effect Reliability
    g.add_node(
        "ie_dist_reliability",
        "IE2: Distributed & Effect Fault",
        "intermediate_event",
        "fault",
    );
    g.add_node(
        "gate_or_dist",
        "OR: Effect Reliability Gate",
        "or_gate",
        "gate",
    );
    g.add_node(
        "gate_and_partition",
        "AND: Unmitigated Partition",
        "and_gate",
        "gate",
    );

    let partition_label = if model.has_partition_logic {
        "BE3: Network Partition / Split-Brain (Saga/Quorum)"
    } else {
        "BE3: Network Partition / Split-Brain"
    };
    let timeout_label = if model.has_timeout_logic {
        "BE4: Effect / RPC Timeout (Deadline Exceeded)"
    } else {
        "BE4: Effect / RPC Timeout"
    };
    g.add_node(
        "be_network_partition",
        partition_label,
        "basic_event",
        "fault",
    );
    g.add_node(
        "be_retry_exhausted",
        "BE5: Retry / Quorum Budget Exhausted",
        "basic_event",
        "fault",
    );
    g.add_node("be_timeout", timeout_label, "basic_event", "fault");

    // Optional Branch C: Boundary & Security (when Zone C or Secret detected)
    let has_sec_branch = model.has_zone_c || model.has_secret;
    if has_sec_branch {
        g.add_node(
            "ie_boundary_sec",
            "IE3: Boundary & Security Fault",
            "intermediate_event",
            "fault",
        );
        g.add_node("gate_or_sec", "OR: Boundary Gate", "or_gate", "gate");
        if model.has_zone_c {
            g.add_node(
                "be_zone_c_trap",
                "BE6: Zone C Host-Adapter Trap",
                "basic_event",
                "fault",
            );
        }
        if model.has_secret {
            g.add_node(
                "be_secret_leak",
                "BE7: Secret / Ingress Taint Leak",
                "basic_event",
                "fault",
            );
        }
    }

    // Wire FTA edges (Top -> Gates -> Basic Events)
    g.add_edge("fta_top", "gate_or_root", "caused by", false);
    g.add_edge("gate_or_root", "ie_domain_safety", "OR", false);
    g.add_edge("gate_or_root", "ie_dist_reliability", "OR", false);

    g.add_edge("ie_domain_safety", "gate_or_domain", "caused by", false);
    g.add_edge("gate_or_domain", "be_overflow", "OR", false);
    g.add_edge("gate_or_domain", "be_guard_violation", "OR", false);

    g.add_edge("ie_dist_reliability", "gate_or_dist", "caused by", false);
    g.add_edge("gate_or_dist", "gate_and_partition", "OR", false);
    g.add_edge("gate_or_dist", "be_timeout", "OR", false);
    g.add_edge("gate_and_partition", "be_network_partition", "AND", false);
    g.add_edge("gate_and_partition", "be_retry_exhausted", "AND", false);

    if has_sec_branch {
        g.add_edge("gate_or_root", "ie_boundary_sec", "OR", false);
        g.add_edge("ie_boundary_sec", "gate_or_sec", "caused by", false);
        if model.has_zone_c {
            g.add_edge("gate_or_sec", "be_zone_c_trap", "OR", false);
        }
        if model.has_secret {
            g.add_edge("gate_or_sec", "be_secret_leak", "OR", false);
        }
    }

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart TB");
    for (id, label, kind, _) in &g.nodes {
        let esc = escape_mermaid(label);
        match kind.as_str() {
            "or_gate" | "and_gate" => {
                let _ = writeln!(mermaid, "  {}{{{{\"{}\"}}}}", id, esc);
            }
            "basic_event" => {
                let _ = writeln!(mermaid, "  {}([\"{}\"])", id, esc);
            }
            _ => {
                let _ = writeln!(mermaid, "  {}[\"{}\"]", id, esc);
            }
        }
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
    let _ = writeln!(dot, "digraph fault_tree_fta {{");
    let _ = writeln!(dot, "  rankdir=TB;");
    let _ = writeln!(dot, "  node [fontname=\"Helvetica\", fontsize=10];");
    for (id, label, kind, _) in &g.nodes {
        let attrs = match kind.as_str() {
            "top_event" => "shape=box, style=filled, fillcolor=\"#ffe4e6\", color=\"#e11d48\"",
            "or_gate" => {
                "shape=invtrapezium, style=filled, fillcolor=\"#ede9fe\", color=\"#7c3aed\""
            }
            "and_gate" => "shape=hexagon, style=filled, fillcolor=\"#fef3c7\", color=\"#d97706\"",
            "basic_event" => {
                "shape=ellipse, style=filled, fillcolor=\"#fff1f2\", color=\"#be123c\""
            }
            _ => "shape=box, style=filled, fillcolor=\"#f8fafc\", color=\"#475569\"",
        };
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", {}];",
            id,
            escape_dot(label),
            attrs
        );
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

    // Minimal Cut Sets (Boolean expansion of OR / AND gates)
    let mut cut_sets: Vec<Vec<&str>> = vec![
        vec!["be_overflow"],
        vec!["be_guard_violation"],
        vec!["be_network_partition", "be_retry_exhausted"],
        vec!["be_timeout"],
    ];
    if model.has_zone_c {
        cut_sets.push(vec!["be_zone_c_trap"]);
    }
    if model.has_secret {
        cut_sets.push(vec!["be_secret_leak"]);
    }

    // Extra Format: FTA Open-PSA Cut-Set JSON
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"diagram\": \"fault_tree_fta\",");
    let _ = writeln!(
        json,
        "  \"project\": \"{}\",",
        escape_json(&model.project_name)
    );
    let _ = writeln!(json, "  \"top_event\": \"{}\",", escape_json(&top_label));
    let _ = writeln!(json, "  \"gates\": [");
    let gates: Vec<(&str, &str)> = g
        .nodes
        .iter()
        .filter(|(_, _, kind, _)| kind == "or_gate" || kind == "and_gate")
        .map(|(id, _, kind, _)| (id.as_str(), if kind == "or_gate" { "OR" } else { "AND" }))
        .collect();
    for (idx, (gid, gtype)) in gates.iter().enumerate() {
        let comma = if idx + 1 < gates.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "    {{\"id\": \"{}\", \"type\": \"{}\"}}{}",
            escape_json(gid),
            gtype,
            comma
        );
    }
    let _ = writeln!(json, "  ],");
    let _ = writeln!(json, "  \"minimal_cut_sets\": [");
    for (idx, cs) in cut_sets.iter().enumerate() {
        let comma = if idx + 1 < cut_sets.len() { "," } else { "" };
        let items: Vec<String> = cs
            .iter()
            .map(|s| format!("\"{}\"", escape_json(s)))
            .collect();
        let _ = writeln!(json, "    [{}]{}", items.join(", "), comma);
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    EnterpriseDiagramArtifact {
        id: "fault_tree_fta".to_string(),
        title: "Fault Tree Analysis (FTA)".to_string(),
        purpose: "Decomposes top-level system failure through Boolean OR/AND gates into basic fault events (overflow, guard violation, network partition, timeout) and minimal cut sets.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "FTA Open-PSA Cut-Set JSON".to_string(),
        extra_format_body: json,
    }
}

// ---------------------------------------------------------------------------
// 5. Event Storming Diagram
// ---------------------------------------------------------------------------

pub(super) fn build_event_storming(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut g = GraphBuilder::default();

    let mut commands: Vec<(String, String)> = Vec::new();
    let mut aggregates: Vec<(String, String)> = Vec::new();
    let mut domain_events: Vec<(String, String)> = Vec::new();
    let mut policies: Vec<(String, String)> = Vec::new();
    let mut read_models: Vec<(String, String)> = Vec::new();

    for module in &model.modules {
        for design in &module.designs {
            let agg_id = sanitize_id("agg", &format!("{}_{}", module.name, design.name));
            aggregates.push((agg_id, format!("Aggregate: {}", design.name)));

            if design.commands.is_empty() {
                let cmd_id = sanitize_id("cmd", &format!("{}_exec", design.name));
                commands.push((cmd_id, format!("Command: Execute{}", design.name)));
            } else {
                for cmd in &design.commands {
                    let cmd_id = sanitize_id("cmd", &format!("{}_{}", design.name, cmd));
                    commands.push((cmd_id, format!("Command: {cmd}")));
                }
            }

            if design.events.is_empty() {
                let ev_id = sanitize_id("evt", &format!("{}_updated", design.name));
                domain_events.push((ev_id, format!("Event: {}Updated", design.name)));
            } else {
                for ev in &design.events {
                    let ev_id = sanitize_id("evt", &format!("{}_{}", design.name, ev));
                    domain_events.push((ev_id, format!("Event: {ev}")));
                }
            }
        }
        for func in &module.functions {
            if func.is_entry && commands.len() < 8 {
                let cmd_id = sanitize_id("cmd", &format!("{}_{}", module.name, func.name));
                if !commands.iter().any(|(id, _)| id == &cmd_id) {
                    commands.push((cmd_id, format!("Command: {}", func.name)));
                }
            }
            if func.is_policy && policies.len() < 8 {
                let pol_id = sanitize_id("pol", &format!("{}_{}", module.name, func.name));
                if !policies.iter().any(|(id, _)| id == &pol_id) {
                    policies.push((pol_id, format!("Policy: {}", func.name)));
                }
            }
        }
        for rm in &module.read_models {
            let rm_id = sanitize_id("rm", &format!("{}_{}", module.name, rm));
            read_models.push((rm_id, format!("Read Model: {rm}")));
        }
        if read_models.is_empty() {
            for rec in &module.records {
                let rm_id = sanitize_id("rm", &format!("{}_{}_view", module.name, rec));
                read_models.push((rm_id, format!("Read Model: {rec}View")));
            }
        }
    }

    if commands.is_empty() {
        commands.push((
            "cmd_submit_request".to_string(),
            format!("Command: Submit{}Request", model.project_name),
        ));
    }
    if aggregates.is_empty() {
        aggregates.push((
            "agg_core_design".to_string(),
            format!("Aggregate: {}Design", model.project_name),
        ));
    }
    if domain_events.is_empty() {
        domain_events.push((
            "evt_state_committed".to_string(),
            format!("Event: {}StateCommitted", model.project_name),
        ));
    }
    if policies.is_empty() {
        policies.push((
            "pol_project_and_notify".to_string(),
            "Policy: Project & Notify Subscribers".to_string(),
        ));
    }
    if read_models.is_empty() {
        read_models.push((
            "rm_query_projection".to_string(),
            format!("Read Model: {}QueryView", model.project_name),
        ));
    }

    for (id, label) in &commands {
        g.add_node(id, label, "command", "http");
    }
    for (id, label) in &aggregates {
        g.add_node(id, label, "aggregate", "core");
    }
    for (id, label) in &domain_events {
        g.add_node(id, label, "domain_event", "workflow");
    }
    for (id, label) in &policies {
        g.add_node(id, label, "policy", "policy");
    }
    for (id, label) in &read_models {
        g.add_node(id, label, "read_model", "storage");
    }

    // Wire Command -> Aggregate -> Domain Event -> Policy -> Read Model
    for (idx, (cmd_id, _)) in commands.iter().enumerate() {
        let agg_id = &aggregates[idx % aggregates.len()].0;
        g.add_edge(cmd_id, agg_id, "handles", false);
    }
    for (idx, (ev_id, _)) in domain_events.iter().enumerate() {
        let agg_id = &aggregates[idx % aggregates.len()].0;
        g.add_edge(agg_id, ev_id, "emits", false);
        let pol_id = &policies[idx % policies.len()].0;
        g.add_edge(ev_id, pol_id, "triggers", false);
    }
    for (idx, (pol_id, _)) in policies.iter().enumerate() {
        let rm_id = &read_models[idx % read_models.len()].0;
        g.add_edge(pol_id, rm_id, "updates", false);
    }
    g.add_edge(&read_models[0].0, &commands[0].0, "informs", true);

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart LR");
    let _ = writeln!(
        mermaid,
        "  classDef cmd fill:#dbeafe,stroke:#2563eb,color:#1e3a8a;"
    );
    let _ = writeln!(
        mermaid,
        "  classDef agg fill:#fef9c3,stroke:#ca8a04,color:#713f12;"
    );
    let _ = writeln!(
        mermaid,
        "  classDef evt fill:#ffedd5,stroke:#ea580c,color:#7c2d12;"
    );
    let _ = writeln!(
        mermaid,
        "  classDef pol fill:#f3e8ff,stroke:#9333ea,color:#581c87;"
    );
    let _ = writeln!(
        mermaid,
        "  classDef rmd fill:#dcfce7,stroke:#16a34a,color:#14532d;"
    );
    for (id, label) in &commands {
        let _ = writeln!(mermaid, "  {}[\"{}\"]:::cmd", id, escape_mermaid(label));
    }
    for (id, label) in &aggregates {
        let _ = writeln!(mermaid, "  {}[\"{}\"]:::agg", id, escape_mermaid(label));
    }
    for (id, label) in &domain_events {
        let _ = writeln!(mermaid, "  {}[\"{}\"]:::evt", id, escape_mermaid(label));
    }
    for (id, label) in &policies {
        let _ = writeln!(mermaid, "  {}[\"{}\"]:::pol", id, escape_mermaid(label));
    }
    for (id, label) in &read_models {
        let _ = writeln!(mermaid, "  {}[\"{}\"]:::rmd", id, escape_mermaid(label));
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
    let _ = writeln!(dot, "digraph event_storming {{");
    let _ = writeln!(dot, "  rankdir=LR;");
    let _ = writeln!(
        dot,
        "  node [fontname=\"Helvetica\", fontsize=10, shape=note, style=filled];"
    );
    for (id, label) in &commands {
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", fillcolor=\"#dbeafe\", color=\"#2563eb\"];",
            id,
            escape_dot(label)
        );
    }
    for (id, label) in &aggregates {
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", fillcolor=\"#fef9c3\", color=\"#ca8a04\"];",
            id,
            escape_dot(label)
        );
    }
    for (id, label) in &domain_events {
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", fillcolor=\"#ffedd5\", color=\"#ea580c\"];",
            id,
            escape_dot(label)
        );
    }
    for (id, label) in &policies {
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", fillcolor=\"#f3e8ff\", color=\"#9333ea\"];",
            id,
            escape_dot(label)
        );
    }
    for (id, label) in &read_models {
        let _ = writeln!(
            dot,
            "  {} [label=\"{}\", fillcolor=\"#dcfce7\", color=\"#16a34a\"];",
            id,
            escape_dot(label)
        );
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

    // Extra Format: Event Storming Sticky-Note JSON
    let mut json = String::new();
    let _ = writeln!(json, "{{");
    let _ = writeln!(json, "  \"diagram\": \"event_storming\",");
    let _ = writeln!(
        json,
        "  \"project\": \"{}\",",
        escape_json(&model.project_name)
    );
    let _ = writeln!(json, "  \"stickies\": [");
    for (idx, (id, label, kind, _)) in g.nodes.iter().enumerate() {
        let comma = if idx + 1 < g.nodes.len() { "," } else { "" };
        let color = match kind.as_str() {
            "command" => "blue",
            "aggregate" => "yellow",
            "domain_event" => "orange",
            "policy" => "lilac",
            "read_model" => "green",
            _ => "gray",
        };
        let _ = writeln!(
            json,
            "    {{\"id\": \"{}\", \"kind\": \"{}\", \"color\": \"{}\", \"label\": \"{}\"}}{}",
            escape_json(id),
            escape_json(kind),
            color,
            escape_json(label),
            comma
        );
    }
    let _ = writeln!(json, "  ],");
    let _ = writeln!(json, "  \"links\": [");
    for (idx, (from, to, label, dashed)) in g.edges.iter().enumerate() {
        let comma = if idx + 1 < g.edges.len() { "," } else { "" };
        let _ = writeln!(
            json,
            "    {{\"from\": \"{}\", \"to\": \"{}\", \"relation\": \"{}\", \"feedback\": {}}}{}",
            escape_json(from),
            escape_json(to),
            escape_json(label),
            dashed,
            comma
        );
    }
    let _ = writeln!(json, "  ]");
    let _ = writeln!(json, "}}");

    EnterpriseDiagramArtifact {
        id: "event_storming".to_string(),
        title: "Event Storming Diagram".to_string(),
        purpose: "Traces domain-driven Event Storming sticky-note flows from Command through Aggregate/Design and Domain Event to Policy and Read Model.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "Event Storming Sticky-Note JSON".to_string(),
        extra_format_body: json,
    }
}

// ---------------------------------------------------------------------------
// 6. Component & Service Mesh Interaction Topology
// ---------------------------------------------------------------------------

fn protocol_for_port(port: &str) -> (&'static str, &'static str) {
    match port {
        "Db" => ("SQL / TLS 1.3", "db"),
        "Http" => ("HTTPS / mTLS", "http"),
        "Queue" => ("AMQP / Outbox", "queue"),
        "Cache" => ("RESP / TLS", "storage"),
        "Vault" => ("HTTPS / KMS mTLS", "security"),
        "Clock" => ("Monotonic / NTP", "core"),
        "Audit" => ("OTLP / gRPC", "workflow"),
        _ => ("Typed Effect RPC", "effect"),
    }
}

pub(super) fn build_component_mesh(model: &ProjectModel) -> EnterpriseDiagramArtifact {
    let mut g = GraphBuilder::default();

    // Mesh Ingress Gateway
    g.add_node(
        "mesh_ingress",
        "Service Mesh Ingress (Envoy / mTLS)",
        "gateway",
        "entry",
    );

    // Service components derived from Gift modules
    let mut services: Vec<(String, String, String)> = Vec::new();
    let mut mod_to_svc: BTreeMap<String, String> = BTreeMap::new();
    for module in &model.modules {
        let sid = sanitize_id("svc", &module.name);
        let label = format!("Service: {}", module.name);
        let zone_hint = if module.has_zone_c {
            TrustZone::ZoneC.as_label()
        } else if !module.declared_effects.is_empty() {
            TrustZone::ZoneB.as_label()
        } else {
            TrustZone::ZoneA.as_label()
        };
        g.add_node(&sid, &label, zone_hint, "core");
        mod_to_svc.insert(module.name.clone(), sid.clone());
        services.push((sid, module.name.clone(), zone_hint.to_string()));
    }
    if services.is_empty() {
        let sid = sanitize_id("svc", &model.project_name);
        let label = format!("Service: {}", model.project_name);
        g.add_node(&sid, &label, "Zone B (dist_m2)", "core");
        services.push((
            sid,
            model.project_name.clone(),
            "Zone B (dist_m2)".to_string(),
        ));
    }

    // Canonical 4 Effect Ports (Db, Http, Queue, Cache) + any extra declared ports
    let mut port_names: BTreeSet<String> = BTreeSet::new();
    for canonical in ["Db", "Http", "Queue", "Cache"] {
        port_names.insert(canonical.to_string());
    }
    for eff in &model.all_effects {
        port_names.insert(eff.clone());
    }

    let mut port_ids: BTreeMap<String, String> = BTreeMap::new();
    for port in &port_names {
        let pid = sanitize_id("port", port);
        let (proto, group) = protocol_for_port(port);
        let active = model.all_effects.contains(port);
        let label = if active {
            format!("Effect Port: {port} ({proto})")
        } else {
            format!("Effect Port: {port} [standby]")
        };
        g.add_node(&pid, &label, "effect_port", group);
        port_ids.insert(port.clone(), pid);
    }

    // Connect Ingress to entry services (or first service)
    let mut connected_ingress = false;
    for module in &model.modules {
        if module.functions.iter().any(|f| f.is_entry)
            && let Some(sid) = mod_to_svc.get(&module.name)
        {
            g.add_edge("mesh_ingress", sid, "HTTPS / mTLS", false);
            connected_ingress = true;
        }
    }
    if !connected_ingress {
        g.add_edge("mesh_ingress", &services[0].0, "HTTPS / mTLS", false);
    }

    // Service-to-service edges from imports and active effect port edges
    for module in &model.modules {
        if let Some(from_sid) = mod_to_svc.get(&module.name) {
            for imp in &module.imports {
                if let Some(to_sid) = mod_to_svc.get(imp)
                    && from_sid != to_sid
                {
                    g.add_edge(from_sid, to_sid, "gRPC / Internal Mesh", false);
                }
            }
            for eff in &module.declared_effects {
                if let Some(pid) = port_ids.get(eff) {
                    let (proto, _) = protocol_for_port(eff);
                    g.add_edge(from_sid, pid, proto, false);
                }
            }
        }
    }

    // Ensure every canonical port has a clear topology edge (dashed standby if unused)
    let primary_svc = services[0].0.clone();
    for (port, pid) in &port_ids {
        let is_connected = g.edges.iter().any(|(_, to, _, _)| to == pid);
        if !is_connected {
            let (proto, _) = protocol_for_port(port);
            g.add_edge(&primary_svc, pid, &format!("{proto} (standby)"), true);
        }
    }

    // Mermaid
    let mut mermaid = String::new();
    let _ = writeln!(mermaid, "flowchart LR");
    let _ = writeln!(
        mermaid,
        "  mesh_ingress([\"Service Mesh Ingress (Envoy / mTLS)\"])"
    );
    let _ = writeln!(mermaid, "  subgraph MeshServices[\"Service Components\"]");
    for (sid, name, _) in &services {
        let _ = writeln!(
            mermaid,
            "    {}[\"Service: {}\"]",
            sid,
            escape_mermaid(name)
        );
    }
    let _ = writeln!(mermaid, "  end");
    let _ = writeln!(mermaid, "  subgraph EffectPorts[\"Typed Effect Ports\"]");
    for (port, pid) in &port_ids {
        let (proto, _) = protocol_for_port(port);
        let _ = writeln!(
            mermaid,
            "    {}[(\"Port: {} ({})\")]",
            pid,
            escape_mermaid(port),
            escape_mermaid(proto)
        );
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
    let _ = writeln!(dot, "digraph component_mesh {{");
    let _ = writeln!(dot, "  rankdir=LR;");
    let _ = writeln!(dot, "  node [fontname=\"Helvetica\", fontsize=10];");
    let _ = writeln!(
        dot,
        "  mesh_ingress [label=\"Service Mesh Ingress\\n(Envoy / mTLS)\", shape=hexagon, style=filled, fillcolor=\"#eef2ff\"];"
    );
    let _ = writeln!(
        dot,
        "  subgraph cluster_services {{ label=\"Services\"; style=rounded; color=\"#2563eb\";"
    );
    for (sid, name, zone) in &services {
        let _ = writeln!(
            dot,
            "    {} [label=\"Service: {}\\n{}\", shape=component, style=filled, fillcolor=\"#f8fafc\"];",
            sid,
            escape_dot(name),
            escape_dot(zone)
        );
    }
    let _ = writeln!(dot, "  }}");
    let _ = writeln!(
        dot,
        "  subgraph cluster_effect_ports {{ label=\"Typed Effect Ports\"; style=rounded; color=\"#059669\";"
    );
    for (port, pid) in &port_ids {
        let (proto, _) = protocol_for_port(port);
        let shape = match port.as_str() {
            "Db" | "Cache" => "cylinder",
            "Queue" => "cds",
            _ => "box3d",
        };
        let _ = writeln!(
            dot,
            "    {} [label=\"{}\\n{}\", shape={}, style=filled, fillcolor=\"#ecfdf5\"];",
            pid,
            escape_dot(port),
            escape_dot(proto),
            shape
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

    // Extra Format: Service Mesh Topology YAML
    let mut yaml = String::new();
    let _ = writeln!(yaml, "apiVersion: gift.atlas/v1");
    let _ = writeln!(yaml, "kind: ServiceMeshTopology");
    let _ = writeln!(yaml, "project: {}", escape_yaml_str(&model.project_name));
    let _ = writeln!(yaml, "services:");
    for (sid, name, zone) in &services {
        let _ = writeln!(yaml, "  - id: {}", escape_yaml_str(sid));
        let _ = writeln!(yaml, "    name: {}", escape_yaml_str(name));
        let _ = writeln!(yaml, "    zone: {}", escape_yaml_str(zone));
    }
    let _ = writeln!(yaml, "effect_ports:");
    for (port, pid) in &port_ids {
        let (proto, _) = protocol_for_port(port);
        let status = if model.all_effects.contains(port) {
            "active"
        } else {
            "standby"
        };
        let _ = writeln!(yaml, "  - id: {}", escape_yaml_str(pid));
        let _ = writeln!(yaml, "    port: {}", escape_yaml_str(port));
        let _ = writeln!(yaml, "    protocol: {}", escape_yaml_str(proto));
        let _ = writeln!(yaml, "    status: {}", status);
    }
    let _ = writeln!(yaml, "edges:");
    for (from, to, label, dashed) in &g.edges {
        let _ = writeln!(yaml, "  - from: {}", escape_yaml_str(from));
        let _ = writeln!(yaml, "    to: {}", escape_yaml_str(to));
        let _ = writeln!(yaml, "    protocol: {}", escape_yaml_str(label));
        let _ = writeln!(yaml, "    standby: {}", dashed);
    }

    EnterpriseDiagramArtifact {
        id: "component_mesh".to_string(),
        title: "Component & Service Mesh Interaction Topology".to_string(),
        purpose: "Maps services, typed Effect Ports (Db, Http, Queue, Cache), and protocol edges across the runtime mesh.".to_string(),
        nodes: g.nodes,
        edges: g.edges,
        mermaid,
        dot,
        extra_format_name: "Service Mesh Topology YAML".to_string(),
        extra_format_body: yaml,
    }
}
