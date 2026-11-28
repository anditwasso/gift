//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

const LIMIT_16K_U64: u64 = 16_384;
const LIMIT_4K_U64: u64 = 4_096;
use std::collections::{BTreeMap, BTreeSet};

use super::parser::{FnDef, ParsedProject, clean_ident, strip_keyword_prefix};
use super::{DataSecDiagramArtifact, escape_dot, escape_mermaid, push_line, sanitize_id};

// ============================================================================
// Diagram 5: Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap
// ============================================================================

fn estimate_type_bytes(ty: &str, record_sizes: &BTreeMap<String, u64>) -> u64 {
    let base = clean_ident(ty);
    if let Some(&sz) = record_sizes.get(&base) {
        return sz;
    }
    match base.as_str() {
        "Bool" | "U8" | "I8" => 1,
        "U16" | "I16" => 2,
        "U32" | "I32" | "F32" => 4,
        "Int" | "U64" | "I64" | "F64" | "Decimal" | "Duration" => 8,
        "U128" | "I128" | "Bytes16" => 16,
        "Bytes32" | "Hash" | "String" => 32,
        "Bytes64" => 64,
        "Unit" => 0,
        _ => 24,
    }
}

fn estimate_local_stack_and_fuel(func: &FnDef, record_sizes: &BTreeMap<String, u64>) -> (u64, u64) {
    // Base call frame prologue/return address/saved registers (64 bytes).
    let mut stack_bytes: u64 = 64;
    let mut fuel_units: u64 = 10;

    for (_, ptype) in &func.params {
        stack_bytes = stack_bytes.saturating_add(estimate_type_bytes(ptype, record_sizes).max(8));
    }
    stack_bytes = stack_bytes.saturating_add(estimate_type_bytes(&func.ret_type, record_sizes));

    for line in &func.body_lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if strip_keyword_prefix(trimmed, "let").is_some()
            || strip_keyword_prefix(trimmed, "var").is_some()
        {
            stack_bytes = stack_bytes.saturating_add(16);
            fuel_units = fuel_units.saturating_add(4);
        }
        if trimmed.contains("match ") {
            stack_bytes = stack_bytes.saturating_add(32);
            fuel_units = fuel_units.saturating_add(12);
        }
        if trimmed.starts_with("for ") || trimmed.starts_with("while ") {
            stack_bytes = stack_bytes.saturating_add(48);
            fuel_units = fuel_units.saturating_add(60);
        }
        if trimmed.contains("=>") {
            fuel_units = fuel_units.saturating_add(6);
        }
        for op in ["+?", "-?", "*?", "/?"] {
            let count = trimmed.matches(op).count() as u64;
            fuel_units = fuel_units.saturating_add(count.saturating_mul(5));
        }
        let pipe_count = trimmed.matches("|>").count() as u64;
        fuel_units = fuel_units.saturating_add(pipe_count.saturating_mul(8));

        // Explicit large buffer annotations (e.g., `[u8; 4096]` or `stack_buf_8192`)
        if trimmed.contains("4096") {
            stack_bytes = stack_bytes.saturating_add(LIMIT_4K_U64);
        } else if trimmed.contains("8192") {
            stack_bytes = stack_bytes.saturating_add(8_192);
        } else if trimmed.contains("16384") {
            stack_bytes = stack_bytes.saturating_add(LIMIT_16K_U64);
        }
    }

    (stack_bytes, fuel_units)
}

fn compute_transitive_metrics(
    fn_name: &str,
    fn_map: &BTreeMap<String, &FnDef>,
    local_metrics: &BTreeMap<String, (u64, u64)>,
    visiting: &mut BTreeSet<String>,
    target_stack_budget: u64,
) -> (u64, u64, bool) {
    let (local_stack, local_fuel) = local_metrics.get(fn_name).copied().unwrap_or((64, 10));
    if !visiting.insert(fn_name.to_string()) {
        // Recursion detected: conservative bounded-recursion penalty crossing target stack bound if deep.
        return (
            local_stack.saturating_add(target_stack_budget),
            local_fuel.saturating_mul(16),
            true,
        );
    }

    let mut max_callee_stack = 0u64;
    let mut sum_callee_fuel = 0u64;
    let mut recursive = false;

    if let Some(func) = fn_map.get(fn_name) {
        for callee in &func.calls {
            let (c_stack, c_fuel, c_rec) = compute_transitive_metrics(
                callee,
                fn_map,
                local_metrics,
                visiting,
                target_stack_budget,
            );
            if c_stack > max_callee_stack {
                max_callee_stack = c_stack;
            }
            sum_callee_fuel = sum_callee_fuel.saturating_add(c_fuel.saturating_add(15));
            if c_rec {
                recursive = true;
            }
        }
    }

    visiting.remove(fn_name);
    (
        local_stack.saturating_add(max_callee_stack),
        local_fuel.saturating_add(sum_callee_fuel),
        recursive,
    )
}

pub(super) fn build_stack_redline_fuel_heatmap_diagram(
    project_name: &str,
    parsed: &ParsedProject,
    target_stack_budget: u64,
) -> DataSecDiagramArtifact {
    let mut record_sizes: BTreeMap<String, u64> = BTreeMap::new();
    for rec in &parsed.records {
        let mut sz = 0u64;
        for (_, ftype) in &rec.fields {
            sz = sz.saturating_add(estimate_type_bytes(ftype, &record_sizes));
        }
        record_sizes.insert(rec.name.clone(), sz.max(16));
    }

    let mut fn_map: BTreeMap<String, &FnDef> = BTreeMap::new();
    let mut local_metrics: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for func in &parsed.functions {
        fn_map.insert(func.name.clone(), func);
        local_metrics.insert(
            func.name.clone(),
            estimate_local_stack_and_fuel(func, &record_sizes),
        );
    }

    let mut rows: Vec<(String, String, u64, u64, bool)> = Vec::new();
    for func in &parsed.functions {
        let mut visiting = BTreeSet::new();
        let (total_stack, total_fuel, recursive) = compute_transitive_metrics(
            &func.name,
            &fn_map,
            &local_metrics,
            &mut visiting,
            target_stack_budget,
        );
        rows.push((
            func.name.clone(),
            func.file.clone(),
            total_stack,
            total_fuel,
            recursive,
        ));
    }

    // Also include design event handlers as measurable entry points.
    for des in &parsed.designs {
        for ev in &des.events {
            let synthetic = FnDef {
                file: des.file.clone(),
                name: format!("{}.on_{}", des.name, ev.name),
                params: ev.params.clone(),
                ret_type: "Unit".to_string(),
                body_lines: ev.body_lines.clone(),
                calls: BTreeSet::new(),
            };
            let (st, fu) = estimate_local_stack_and_fuel(&synthetic, &record_sizes);
            rows.push((synthetic.name, des.file.clone(), st, fu, false));
        }
    }

    if rows.is_empty() {
        rows.push((
            "baseline_entry".to_string(),
            "baseline.gift".to_string(),
            128,
            25,
            false,
        ));
    }

    // Deterministic sort: highest stack first, then highest fuel, then lexicographical name.
    rows.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.0.cmp(&b.0))
    });

    let mut nodes: Vec<(String, String, String, String)> = Vec::new();
    let mut edges: Vec<(String, String, String, bool)> = Vec::new();
    let mut heatmap_bars: Vec<(String, u64, u64)> = Vec::new();

    let redline_id = "stack_bound_target".to_string();
    nodes.push((
        redline_id.clone(),
        format!("Target-Derived Stack Bound (<= thread_stack/4, {target_stack_budget} B)"),
        "redline".to_string(),
        format!("target_stack_budget_bytes={target_stack_budget}"),
    ));

    let mut csv = String::new();
    push_line(
        &mut csv,
        "function,file,stack_bytes,fuel_units,redline_bytes,headroom_bytes,status",
    );

    let mut dot = String::new();
    push_line(
        &mut dot,
        &format!(
            "digraph stack_fuel_heatmap_{} {{",
            sanitize_id(project_name)
        ),
    );
    push_line(&mut dot, "  rankdir=LR;");
    push_line(
        &mut dot,
        "  node [shape=box, style=filled, fontname=\"Helvetica\"];",
    );
    push_line(
        &mut dot,
        &format!(
            "  {redline_id} [label=\"Target-Derived Stack Bound\\n(<= thread_stack/4, {target_stack_budget} bytes)\", shape=octagon, fillcolor=\"#fdecec\", color=\"#cf222e\"];"
        ),
    );

    for (name, file, stack_b, fuel_u, recursive) in &rows {
        let fid = sanitize_id(&format!("hm_{name}"));
        let exceeds = *stack_b > target_stack_budget;
        let status = if exceeds {
            "REDLINE_EXCEEDED"
        } else if *stack_b >= target_stack_budget / 2 {
            "WARM_WATCH"
        } else {
            "SAFE_GREEN"
        };
        let headroom = target_stack_budget.saturating_sub(*stack_b);

        heatmap_bars.push((name.clone(), *stack_b, *fuel_u));
        nodes.push((
            fid.clone(),
            format!("{name} ({stack_b} B | {fuel_u} fuel)"),
            if exceeds {
                "heat_red"
            } else if *stack_b >= target_stack_budget / 2 {
                "heat_amber"
            } else {
                "heat_green"
            }
            .to_string(),
            format!(
                "file={file}; stack_bytes={stack_b}; fuel={fuel_u}; recursive={recursive}; status={status}"
            ),
        ));

        edges.push((
            fid.clone(),
            redline_id.clone(),
            if exceeds {
                format!(
                    "EXCEEDS by {} B",
                    stack_b.saturating_sub(target_stack_budget)
                )
            } else {
                format!("headroom {headroom} B")
            },
            exceeds,
        ));

        let fill = if exceeds {
            "#fdecec"
        } else if *stack_b >= target_stack_budget / 2 {
            "#fff4e5"
        } else {
            "#e8f8ee"
        };
        push_line(
            &mut dot,
            &format!(
                "  {fid} [label=\"{}\\nstack={} B | fuel={}\", fillcolor=\"{fill}\"];",
                escape_dot(name),
                stack_b,
                fuel_u
            ),
        );
        push_line(
            &mut dot,
            &format!(
                "  {fid} -> {redline_id} [label=\"{}\"{}];",
                if exceeds {
                    "REDLINE_BREACH"
                } else {
                    "within_target_bound"
                },
                if exceeds {
                    ", style=dashed, color=\"#cf222e\""
                } else {
                    ", color=\"#1a7f37\""
                }
            ),
        );

        push_line(
            &mut csv,
            &format!("{name},{file},{stack_b},{fuel_u},{target_stack_budget},{headroom},{status}"),
        );
    }

    // Add static call-graph edges between heatmap nodes
    for func in &parsed.functions {
        let src = sanitize_id(&format!("hm_{}", func.name));
        for callee in &func.calls {
            let dst = sanitize_id(&format!("hm_{callee}"));
            edges.push((src.clone(), dst.clone(), "calls".to_string(), false));
            push_line(&mut dot, &format!("  {src} -> {dst} [label=\"calls\"];"));
        }
    }
    push_line(&mut dot, "}");

    // Render Mermaid xychart-beta bar chart + target-derived stack bound line
    let max_stack = rows
        .iter()
        .map(|r| r.2)
        .max()
        .unwrap_or(1024)
        .max(target_stack_budget);
    let x_labels: String = rows
        .iter()
        .map(|r| format!("\"{}\"", escape_mermaid(&r.0)))
        .collect::<Vec<_>>()
        .join(", ");
    let stack_series: String = rows
        .iter()
        .map(|r| r.2.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let redline_series: String = rows
        .iter()
        .map(|_| target_stack_budget.to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let mut mmd = String::new();
    push_line(&mut mmd, "xychart-beta");
    push_line(
        &mut mmd,
        &format!(
            "    title \"Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost — {}\"",
            escape_mermaid(project_name)
        ),
    );
    push_line(&mut mmd, &format!("    x-axis [{x_labels}]"));
    push_line(
        &mut mmd,
        &format!(
            "    y-axis \"Stack Bytes (Target-Derived Bound {target_stack_budget} B)\" 0 --> {max_stack}"
        ),
    );
    push_line(&mut mmd, &format!("    bar [{stack_series}]"));
    push_line(&mut mmd, &format!("    line [{redline_series}]"));

    DataSecDiagramArtifact {
        id: "stack_redline_fuel_heatmap".to_string(),
        title: format!(
            "Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — {project_name}"
        ),
        purpose: format!(
            "Quantifies worst-case static call-stack depth in bytes against the Target-Derived Stack Bound (<= thread_stack/4, active budget {target_stack_budget} B) alongside deterministic per-function fuel cost."
        ),
        nodes,
        edges,
        heatmap_bars,
        redline_val: target_stack_budget,
        redline_label: "Target-Derived Stack Bound (<= thread_stack/4)".to_string(),
        mermaid: mmd,
        dot,
        extra_format_name: "flame_metrics_csv".to_string(),
        extra_format_body: csv,
    }
}
