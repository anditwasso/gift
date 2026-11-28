// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

const BUF_CAP_4K: usize = 4_096;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A node in a layered directed graph rendered to native SVG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgNode {
    pub id: String,
    pub label: String,
    pub sublabel: String,
    pub group: String,
}

/// A directed edge between two nodes in a layered graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgEdge {
    pub from: String,
    pub to: String,
    pub label: String,
    pub dashed: bool,
}

#[derive(Debug, Clone, Copy)]
struct GroupStyle {
    fill: &'static str,
    stroke: &'static str,
    badge_fill: &'static str,
    text: &'static str,
}

const PALETTE: [GroupStyle; 8] = [
    GroupStyle {
        fill: "#eef2ff",
        stroke: "#4f46e5",
        badge_fill: "#e0e7ff",
        text: "#1e1b4b",
    },
    GroupStyle {
        fill: "#ecfeff",
        stroke: "#0891b2",
        badge_fill: "#cffafe",
        text: "#164e63",
    },
    GroupStyle {
        fill: "#ecfdf5",
        stroke: "#059669",
        badge_fill: "#d1fae5",
        text: "#064e3b",
    },
    GroupStyle {
        fill: "#fffbeb",
        stroke: "#d97706",
        badge_fill: "#fef3c7",
        text: "#78350f",
    },
    GroupStyle {
        fill: "#fff1f2",
        stroke: "#e11d48",
        badge_fill: "#ffe4e6",
        text: "#881337",
    },
    GroupStyle {
        fill: "#f5f3ff",
        stroke: "#7c3aed",
        badge_fill: "#ede9fe",
        text: "#4c1d95",
    },
    GroupStyle {
        fill: "#f0fdfa",
        stroke: "#0d9488",
        badge_fill: "#ccfbf1",
        text: "#134e4a",
    },
    GroupStyle {
        fill: "#f1f5f9",
        stroke: "#475569",
        badge_fill: "#e2e8f0",
        text: "#0f172a",
    },
];

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn style_for_group(group: &str) -> GroupStyle {
    let key = group.trim().to_ascii_lowercase();
    match key.as_str() {
        "state" | "fsm" | "kernel" | "core" | "entry" => PALETTE[0],
        "effect" | "io" | "network" | "http" | "rpc" => PALETTE[1],
        "db" | "sql" | "storage" | "ledger" | "vault" | "commit" => PALETTE[2],
        "saga" | "workflow" | "outbox" | "async" | "queue" => PALETTE[3],
        "error" | "fault" | "compensation" | "deny" | "taint" | "abort" => PALETTE[4],
        "verify" | "proof" | "smt" | "policy" | "security" | "gate" => PALETTE[5],
        "actor" | "client" | "user" | "ui" | "external" => PALETTE[6],
        "" | "default" => PALETTE[7],
        _ => {
            let idx = (fnv1a_64(key.as_bytes()) as usize) % PALETTE.len();
            PALETTE[idx]
        }
    }
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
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

fn truncate_label(input: &str, max_chars: usize) -> String {
    let count = input.chars().count();
    if count <= max_chars {
        return input.to_string();
    }
    if max_chars <= 3 {
        return input.chars().take(max_chars).collect();
    }
    let mut out: String = input.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

/// Breaks cycles deterministically via iterative DFS over sorted adjacency lists.
/// Returns the set of back-edges `(u, v)` to exclude from DAG layering.
fn detect_back_edges(node_count: usize, adj: &[Vec<usize>]) -> BTreeSet<(usize, usize)> {
    let mut state = vec![0u8; node_count];
    let mut back_edges = BTreeSet::new();
    let mut stack: Vec<(usize, usize)> = Vec::new();

    for start in 0..node_count {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        stack.push((start, 0));

        while let Some((u, next_idx)) = stack.last_mut() {
            let u_idx = *u;
            if *next_idx < adj[u_idx].len() {
                let v = adj[u_idx][*next_idx];
                *next_idx += 1;
                if state[v] == 0 {
                    state[v] = 1;
                    stack.push((v, 0));
                } else if state[v] == 1 {
                    back_edges.insert((u_idx, v));
                }
            } else {
                state[u_idx] = 2;
                stack.pop();
            }
        }
    }

    back_edges
}

/// Computes Sugiyama topological layer assignment on the acyclic subgraph.
fn assign_layers(node_count: usize, dag_edges: &[(usize, usize)]) -> Vec<usize> {
    let mut dag_adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut in_degree = vec![0usize; node_count];

    for &(u, v) in dag_edges {
        dag_adj[u].push(v);
        in_degree[v] += 1;
    }

    let mut ready = BTreeSet::new();
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            ready.insert(idx);
        }
    }

    let mut layers = vec![0usize; node_count];
    while let Some(u) = ready.pop_first() {
        let next_layer = layers[u] + 1;
        for &v in &dag_adj[u] {
            if next_layer > layers[v] {
                layers[v] = next_layer;
            }
            in_degree[v] = in_degree[v].saturating_sub(1);
            if in_degree[v] == 0 {
                ready.insert(v);
            }
        }
    }

    layers
}

/// Performs deterministic barycenter crossing reduction (top-down and bottom-up sweeps).
fn reduce_crossings(
    layer_buckets: &mut [Vec<usize>],
    node_count: usize,
    dag_edges: &[(usize, usize)],
) {
    if layer_buckets.len() <= 1 {
        return;
    }

    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    for &(u, v) in dag_edges {
        succs[u].push(v);
        preds[v].push(u);
    }

    let mut pos_in_layer = vec![0usize; node_count];
    for bucket in layer_buckets.iter() {
        for (pos, &node_idx) in bucket.iter().enumerate() {
            pos_in_layer[node_idx] = pos;
        }
    }

    // Two full down-up passes are sufficient for clean deterministic ordering.
    for _pass in 0..2 {
        // Top-down sweep
        for bucket in layer_buckets.iter_mut().skip(1) {
            bucket.sort_by_key(|&node_idx| {
                let neighbors = &preds[node_idx];
                let bary = if neighbors.is_empty() {
                    pos_in_layer[node_idx].saturating_mul(1000)
                } else {
                    let sum: usize = neighbors.iter().map(|&p| pos_in_layer[p]).sum();
                    (sum.saturating_mul(1000)) / neighbors.len()
                };
                (bary, node_idx)
            });
            for (pos, &node_idx) in bucket.iter().enumerate() {
                pos_in_layer[node_idx] = pos;
            }
        }

        // Bottom-up sweep
        for l in (0..layer_buckets.len().saturating_sub(1)).rev() {
            let bucket = &mut layer_buckets[l];
            bucket.sort_by_key(|&node_idx| {
                let neighbors = &succs[node_idx];
                let bary = if neighbors.is_empty() {
                    pos_in_layer[node_idx].saturating_mul(1000)
                } else {
                    let sum: usize = neighbors.iter().map(|&s| pos_in_layer[s]).sum();
                    (sum.saturating_mul(1000)) / neighbors.len()
                };
                (bary, node_idx)
            });
            for (pos, &node_idx) in bucket.iter().enumerate() {
                pos_in_layer[node_idx] = pos;
            }
        }
    }
}

/// Renders a deterministic Sugiyama layered directed graph as standalone native SVG.
pub fn render_layered_svg(title: &str, nodes: &[SvgNode], edges: &[SvgEdge]) -> String {
    const NODE_W: f64 = 192.0;
    const NODE_H: f64 = 64.0;
    const H_GAP: f64 = 52.0;
    const V_GAP: f64 = 86.0;
    const MARGIN_X: f64 = 64.0;
    const HEADER_H: f64 = 52.0;
    const LEGEND_H: f64 = 38.0;
    const MARGIN_BOTTOM: f64 = 48.0;

    let mut svg = String::with_capacity(BUF_CAP_4K);
    let escaped_title = xml_escape(title);

    // Deduplicate nodes by id while preserving deterministic input order.
    let mut unique_nodes: Vec<&SvgNode> = Vec::with_capacity(nodes.len());
    let mut id_to_idx: BTreeMap<&str, usize> = BTreeMap::new();
    for node in nodes {
        if !id_to_idx.contains_key(node.id.as_str()) {
            let idx = unique_nodes.len();
            id_to_idx.insert(node.id.as_str(), idx);
            unique_nodes.push(node);
        }
    }

    let n = unique_nodes.len();
    if n == 0 {
        let _ = writeln!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 180\" width=\"640\" height=\"180\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
        );
        let _ = writeln!(
            svg,
            "  <defs><marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#475569\"/></marker></defs>"
        );
        let _ = writeln!(
            svg,
            "  <rect width=\"640\" height=\"180\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"40\" text-anchor=\"middle\" font-size=\"17\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"108\" text-anchor=\"middle\" font-size=\"13\" fill=\"#64748b\">No nodes to display</text>"
        );
        let _ = writeln!(svg, "</svg>");
        return svg;
    }

    // Resolve edges against known node indices.
    let mut resolved_edges: Vec<(usize, usize, &SvgEdge)> = Vec::new();
    let mut adj_sets: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    for edge in edges {
        if let (Some(&u), Some(&v)) = (
            id_to_idx.get(edge.from.as_str()),
            id_to_idx.get(edge.to.as_str()),
        ) {
            resolved_edges.push((u, v, edge));
            if u != v {
                adj_sets[u].insert(v);
            }
        }
    }

    let adj: Vec<Vec<usize>> = adj_sets
        .into_iter()
        .map(|s| s.into_iter().collect())
        .collect();

    // Phase 1: Deterministic cycle breaking.
    let back_edges = detect_back_edges(n, &adj);

    let mut dag_edge_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (u, neighbors) in adj.iter().enumerate() {
        for &v in neighbors {
            if !back_edges.contains(&(u, v)) {
                dag_edge_set.insert((u, v));
            }
        }
    }
    let dag_edges: Vec<(usize, usize)> = dag_edge_set.into_iter().collect();

    // Phase 2: Topological longest-path layer assignment.
    let node_layers = assign_layers(n, &dag_edges);
    let max_layer = node_layers.iter().copied().max().unwrap_or(0);
    let num_layers = max_layer + 1;

    let mut layer_buckets: Vec<Vec<usize>> = vec![Vec::new(); num_layers];
    for (idx, &l) in node_layers.iter().enumerate() {
        layer_buckets[l].push(idx);
    }

    // Phase 3: Barycenter crossing reduction.
    reduce_crossings(&mut layer_buckets, n, &dag_edges);

    // Collect distinct groups for the legend bar (sorted deterministically).
    let mut groups: BTreeSet<&str> = BTreeSet::new();
    for node in &unique_nodes {
        let g = if node.group.trim().is_empty() {
            "default"
        } else {
            node.group.as_str()
        };
        groups.insert(g);
    }

    // Phase 4: Coordinate assignment with horizontal centering per layer.
    let max_nodes_in_layer = layer_buckets.iter().map(Vec::len).max().unwrap_or(1);
    let graph_w = (max_nodes_in_layer as f64) * NODE_W
        + ((max_nodes_in_layer.saturating_sub(1)) as f64) * H_GAP;

    let has_back_or_loop = resolved_edges
        .iter()
        .any(|&(u, v, _)| u == v || node_layers[v] < node_layers[u]);
    let right_gutter = if has_back_or_loop { 108.0 } else { 0.0 };

    let legend_est_w: f64 = groups
        .iter()
        .map(|g| (truncate_label(g, 18).chars().count() as f64) * 7.2 + 44.0)
        .sum::<f64>()
        + 64.0;

    let svg_w = (graph_w + 2.0 * MARGIN_X + right_gutter)
        .max(legend_est_w)
        .max(680.0);
    let top_y = HEADER_H + LEGEND_H + 22.0;
    let svg_h = top_y
        + (num_layers as f64) * NODE_H
        + ((num_layers.saturating_sub(1)) as f64) * V_GAP
        + MARGIN_BOTTOM;

    let mut coords = vec![(0.0f64, 0.0f64); n];
    let usable_w = svg_w - right_gutter;
    for (l, bucket) in layer_buckets.iter().enumerate() {
        let k = bucket.len();
        let layer_w = (k as f64) * NODE_W + ((k.saturating_sub(1)) as f64) * H_GAP;
        let start_x = (usable_w - layer_w) / 2.0;
        let y = top_y + (l as f64) * (NODE_H + V_GAP);
        for (pos, &node_idx) in bucket.iter().enumerate() {
            let x = start_x + (pos as f64) * (NODE_W + H_GAP);
            coords[node_idx] = (x, y);
        }
    }

    // Begin SVG document.
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {svg_w:.1} {svg_h:.1}\" width=\"{svg_w:.0}\" height=\"{svg_h:.0}\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
    );
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#475569\"/>"
    );
    let _ = writeln!(svg, "    </marker>");
    let _ = writeln!(
        svg,
        "    <marker id=\"arrow-back\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#e11d48\"/>"
    );
    let _ = writeln!(svg, "    </marker>");
    let _ = writeln!(svg, "  </defs>");

    // Canvas background & header.
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{svg_w:.1}\" height=\"{svg_h:.1}\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"34\" text-anchor=\"middle\" font-size=\"18\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>",
        svg_w / 2.0
    );

    // Legend bar.
    let legend_y = HEADER_H + 6.0;
    let legend_items: Vec<(&str, f64)> = groups
        .iter()
        .map(|&g| {
            let disp = truncate_label(g, 18);
            let w = (disp.chars().count() as f64) * 6.8 + 30.0;
            (g, w)
        })
        .collect();
    let total_legend_w: f64 = legend_items.iter().map(|&(_, w)| w).sum::<f64>()
        + ((legend_items.len().saturating_sub(1)) as f64) * 12.0;
    let mut lx = ((svg_w - total_legend_w) / 2.0).max(24.0);
    let _ = writeln!(svg, "  <g id=\"legend\">");
    for (g, item_w) in legend_items {
        let st = style_for_group(g);
        let disp = xml_escape(&truncate_label(g, 18));
        let _ = writeln!(
            svg,
            "    <rect x=\"{lx:.1}\" y=\"{legend_y:.1}\" width=\"{item_w:.1}\" height=\"24\" rx=\"12\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.2\"/>",
            st.fill, st.stroke
        );
        let _ = writeln!(
            svg,
            "    <circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4.5\" fill=\"{}\"/>",
            lx + 12.0,
            legend_y + 12.0,
            st.stroke
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" font-weight=\"600\" fill=\"{}\">{disp}</text>",
            lx + 22.0,
            legend_y + 16.0,
            st.text
        );
        lx += item_w + 12.0;
    }
    let _ = writeln!(svg, "  </g>");

    // Count parallel edges per (u, v) pair for clean separation.
    let mut pair_totals: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for &(u, v, _) in &resolved_edges {
        *pair_totals.entry((u, v)).or_insert(0) += 1;
    }
    let mut pair_seen: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut back_edge_counter: usize = 0;

    // Render edges first so node boxes sit cleanly above endpoints.
    let _ = writeln!(svg, "  <g id=\"edges\">");
    for &(u, v, edge) in &resolved_edges {
        let total = pair_totals.get(&(u, v)).copied().unwrap_or(1);
        let idx_in_pair = pair_seen.entry((u, v)).or_insert(0);
        let offset_slot = (*idx_in_pair as f64) - ((total.saturating_sub(1)) as f64) / 2.0;
        *idx_in_pair += 1;

        let (ux, uy) = coords[u];
        let (vx, vy) = coords[v];
        let dash_attr = if edge.dashed {
            " stroke-dasharray=\"6,4\""
        } else {
            ""
        };

        let (path_d, label_x, label_y, stroke_color, marker_id) = if u == v {
            // Self-loop on the right side of the node.
            let sx = ux + NODE_W;
            let sy = uy + 18.0;
            let tx = ux + NODE_W;
            let ty = uy + NODE_H - 18.0;
            let cx = ux + NODE_W + 56.0 + offset_slot * 14.0;
            let cy1 = uy - 10.0;
            let cy2 = uy + NODE_H + 10.0;
            let d =
                format!("M {sx:.1} {sy:.1} C {cx:.1} {cy1:.1}, {cx:.1} {cy2:.1}, {tx:.1} {ty:.1}");
            (d, cx - 8.0, uy + NODE_H / 2.0, "#e11d48", "arrow-back")
        } else if node_layers[v] > node_layers[u] {
            // Standard downward Sugiyama edge.
            let sx = ux + NODE_W / 2.0 + offset_slot * 18.0;
            let sy = uy + NODE_H;
            let tx = vx + NODE_W / 2.0 + offset_slot * 18.0;
            let ty = vy - 2.0;
            let dy = (ty - sy).max(28.0);
            let cx1 = sx;
            let cy1 = sy + dy * 0.48;
            let cx2 = tx;
            let cy2 = ty - dy * 0.48;
            let d = format!(
                "M {sx:.1} {sy:.1} C {cx1:.1} {cy1:.1}, {cx2:.1} {cy2:.1}, {tx:.1} {ty:.1}"
            );
            let mx = 0.125 * sx + 0.375 * cx1 + 0.375 * cx2 + 0.125 * tx;
            let my = 0.125 * sy + 0.375 * cy1 + 0.375 * cy2 + 0.125 * ty;
            (d, mx, my, "#475569", "arrow")
        } else if node_layers[v] == node_layers[u] {
            // Same-layer lateral arc.
            let sx = ux + NODE_W / 2.0;
            let sy = uy;
            let tx = vx + NODE_W / 2.0;
            let ty = vy - 2.0;
            let lift = 36.0 + offset_slot.abs() * 14.0;
            let cy = uy - lift;
            let d =
                format!("M {sx:.1} {sy:.1} C {sx:.1} {cy:.1}, {tx:.1} {cy:.1}, {tx:.1} {ty:.1}");
            let mx = (sx + tx) / 2.0;
            let my = 0.25 * sy + 0.75 * cy;
            (d, mx, my, "#475569", "arrow")
        } else {
            // Cycle back-edge routed around the right side.
            let bump = (back_edge_counter as f64) * 18.0;
            back_edge_counter += 1;
            let sx = ux + NODE_W;
            let sy = uy + NODE_H / 2.0;
            let tx = vx + NODE_W + 2.0;
            let ty = vy + NODE_H / 2.0;
            let cx = ux.max(vx) + NODE_W + 58.0 + bump;
            let d =
                format!("M {sx:.1} {sy:.1} C {cx:.1} {sy:.1}, {cx:.1} {ty:.1}, {tx:.1} {ty:.1}");
            let mx = 0.25 * (sx + tx) / 2.0 + 0.75 * cx;
            let my = (sy + ty) / 2.0;
            (d, mx, my, "#e11d48", "arrow-back")
        };

        let _ = writeln!(
            svg,
            "    <path d=\"{path_d}\" fill=\"none\" stroke=\"{stroke_color}\" stroke-width=\"1.8\"{dash_attr} marker-end=\"url(#{marker_id})\"/>"
        );

        let trimmed_label = edge.label.trim();
        if !trimmed_label.is_empty() {
            let short_lbl = truncate_label(trimmed_label, 24);
            let pill_w = (short_lbl.chars().count() as f64) * 6.3 + 16.0;
            let pill_h = 20.0;
            let escaped_lbl = xml_escape(&short_lbl);
            let _ = writeln!(
                svg,
                "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{pill_w:.1}\" height=\"{pill_h:.1}\" rx=\"10\" fill=\"#ffffff\" fill-opacity=\"0.94\" stroke=\"#cbd5e1\" stroke-width=\"1\"/>",
                label_x - pill_w / 2.0,
                label_y - pill_h / 2.0
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{label_x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.5\" font-weight=\"500\" fill=\"#334155\">{escaped_lbl}</text>",
                label_y + 3.8
            );
        }
    }
    let _ = writeln!(svg, "  </g>");

    // Render rounded-rect node boxes.
    let _ = writeln!(svg, "  <g id=\"nodes\">");
    for (idx, node) in unique_nodes.iter().enumerate() {
        let (x, y) = coords[idx];
        let st = style_for_group(&node.group);
        let group_display = if node.group.trim().is_empty() {
            "default"
        } else {
            node.group.trim()
        };
        let escaped_label = xml_escape(&truncate_label(&node.label, 24));
        let escaped_sub = xml_escape(&truncate_label(&node.sublabel, 28));
        let escaped_group = xml_escape(&truncate_label(group_display, 14));

        // Subtle offset drop shadow.
        let _ = writeln!(
            svg,
            "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{NODE_W:.1}\" height=\"{NODE_H:.1}\" rx=\"10\" fill=\"#94a3b8\" fill-opacity=\"0.22\"/>",
            x + 2.0,
            y + 3.0
        );
        // Main rounded-rect node box.
        let _ = writeln!(
            svg,
            "    <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{NODE_W:.1}\" height=\"{NODE_H:.1}\" rx=\"10\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.8\"/>",
            st.fill, st.stroke
        );
        // Compact group badge pill in top-right corner.
        let badge_w = (truncate_label(group_display, 14).chars().count() as f64) * 5.4 + 12.0;
        let badge_x = x + NODE_W - badge_w - 8.0;
        let badge_y = y + 6.0;
        let _ = writeln!(
            svg,
            "    <rect x=\"{badge_x:.1}\" y=\"{badge_y:.1}\" width=\"{badge_w:.1}\" height=\"15\" rx=\"7.5\" fill=\"{}\"/>",
            st.badge_fill
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"8.5\" font-weight=\"600\" fill=\"{}\">{escaped_group}</text>",
            badge_x + badge_w / 2.0,
            badge_y + 10.5,
            st.text
        );

        let cx = x + NODE_W / 2.0;
        if node.sublabel.trim().is_empty() {
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"700\" fill=\"{}\">{escaped_label}</text>",
                y + 40.0,
                st.text
            );
        } else {
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"13\" font-weight=\"700\" fill=\"{}\">{escaped_label}</text>",
                y + 35.0,
                st.text
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.5\" fill=\"#475569\">{escaped_sub}</text>",
                y + 52.0
            );
        }
    }
    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

/// Renders a UML Sequence Diagram in native SVG with actor boxes, vertical dashed lifelines,
/// solid call / dashed return-or-compensation arrows, and numbered step labels.
pub fn render_sequence_svg(
    title: &str,
    actors: &[String],
    messages: &[(String, String, String, bool)],
) -> String {
    const ACTOR_W: f64 = 148.0;
    const ACTOR_H: f64 = 42.0;
    const ACTOR_GAP: f64 = 68.0;
    const MARGIN_X: f64 = 52.0;
    const HEADER_H: f64 = 52.0;
    const STEP_H: f64 = 54.0;

    let mut ordered_actors: Vec<String> = Vec::new();
    let mut actor_to_idx: BTreeMap<String, usize> = BTreeMap::new();

    for actor in actors {
        if !actor_to_idx.contains_key(actor) {
            let idx = ordered_actors.len();
            actor_to_idx.insert(actor.clone(), idx);
            ordered_actors.push(actor.clone());
        }
    }
    for (from, to, _, _) in messages {
        if !actor_to_idx.contains_key(from) {
            let idx = ordered_actors.len();
            actor_to_idx.insert(from.clone(), idx);
            ordered_actors.push(from.clone());
        }
        if !actor_to_idx.contains_key(to) {
            let idx = ordered_actors.len();
            actor_to_idx.insert(to.clone(), idx);
            ordered_actors.push(to.clone());
        }
    }

    let mut svg = String::with_capacity(BUF_CAP_4K);
    let escaped_title = xml_escape(title);

    if ordered_actors.is_empty() {
        let _ = writeln!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 180\" width=\"640\" height=\"180\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
        );
        let _ = writeln!(
            svg,
            "  <rect width=\"640\" height=\"180\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"40\" text-anchor=\"middle\" font-size=\"17\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"108\" text-anchor=\"middle\" font-size=\"13\" fill=\"#64748b\">No actors or messages to display</text>"
        );
        let _ = writeln!(svg, "</svg>");
        return svg;
    }

    let num_actors = ordered_actors.len();
    let has_self_msg = messages.iter().any(|(from, to, _, _)| from == to);
    let extra_right = if has_self_msg { 96.0 } else { 0.0 };

    let content_w =
        (num_actors as f64) * ACTOR_W + ((num_actors.saturating_sub(1)) as f64) * ACTOR_GAP;
    let svg_w = (content_w + 2.0 * MARGIN_X + extra_right).max(640.0);

    let top_actor_y = HEADER_H + 14.0;
    let lifeline_start_y = top_actor_y + ACTOR_H;
    let msg_count = messages.len().max(1);
    let lifeline_end_y = lifeline_start_y + 34.0 + (msg_count as f64) * STEP_H + 22.0;
    let bottom_actor_y = lifeline_end_y;
    let svg_h = bottom_actor_y + ACTOR_H + 30.0;

    let start_x = ((svg_w - extra_right) - content_w) / 2.0;
    let actor_centers: Vec<f64> = (0..num_actors)
        .map(|i| start_x + (i as f64) * (ACTOR_W + ACTOR_GAP) + ACTOR_W / 2.0)
        .collect();

    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {svg_w:.1} {svg_h:.1}\" width=\"{svg_w:.0}\" height=\"{svg_h:.0}\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
    );
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <marker id=\"seq-arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#1e293b\"/>"
    );
    let _ = writeln!(svg, "    </marker>");
    let _ = writeln!(
        svg,
        "    <marker id=\"seq-arrow-dashed\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"#b45309\"/>"
    );
    let _ = writeln!(svg, "    </marker>");
    let _ = writeln!(svg, "  </defs>");

    // Background & title.
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{svg_w:.1}\" height=\"{svg_h:.1}\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"34\" text-anchor=\"middle\" font-size=\"18\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>",
        svg_w / 2.0
    );

    // Vertical dashed lifelines.
    let _ = writeln!(svg, "  <g id=\"lifelines\">");
    for &cx in &actor_centers {
        let _ = writeln!(
            svg,
            "    <line x1=\"{cx:.1}\" y1=\"{lifeline_start_y:.1}\" x2=\"{cx:.1}\" y2=\"{lifeline_end_y:.1}\" stroke=\"#94a3b8\" stroke-width=\"1.6\" stroke-dasharray=\"6,5\"/>"
        );
    }
    let _ = writeln!(svg, "  </g>");

    // Top and bottom actor boxes.
    let _ = writeln!(svg, "  <g id=\"actors\">");
    for (i, actor) in ordered_actors.iter().enumerate() {
        let cx = actor_centers[i];
        let bx = cx - ACTOR_W / 2.0;
        let st = PALETTE[i % PALETTE.len()];
        let escaped_actor = xml_escape(&truncate_label(actor, 19));

        for &by in &[top_actor_y, bottom_actor_y] {
            let _ = writeln!(
                svg,
                "    <rect x=\"{:.1}\" y=\"{:.1}\" width=\"{ACTOR_W:.1}\" height=\"{ACTOR_H:.1}\" rx=\"8\" fill=\"#94a3b8\" fill-opacity=\"0.20\"/>",
                bx + 2.0,
                by + 2.5
            );
            let _ = writeln!(
                svg,
                "    <rect x=\"{bx:.1}\" y=\"{by:.1}\" width=\"{ACTOR_W:.1}\" height=\"{ACTOR_H:.1}\" rx=\"8\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.8\"/>",
                st.fill, st.stroke
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"12.5\" font-weight=\"700\" fill=\"{}\">{escaped_actor}</text>",
                by + 25.5,
                st.text
            );
        }
    }
    let _ = writeln!(svg, "  </g>");

    // Message arrows and numbered step labels.
    let _ = writeln!(svg, "  <g id=\"messages\">");
    for (step_idx, (from, to, label, is_dashed)) in messages.iter().enumerate() {
        let from_idx = actor_to_idx[from];
        let to_idx = actor_to_idx[to];
        let from_x = actor_centers[from_idx];
        let to_x = actor_centers[to_idx];
        let y = lifeline_start_y + 38.0 + (step_idx as f64) * STEP_H;
        let step_num = step_idx + 1;

        let (stroke_color, dash_attr, marker_id, badge_bg) = if *is_dashed {
            (
                "#b45309",
                " stroke-dasharray=\"6,4\"",
                "seq-arrow-dashed",
                "#fef3c7",
            )
        } else {
            ("#1e293b", "", "seq-arrow", "#e0e7ff")
        };

        let short_lbl = truncate_label(label, 34);
        let full_text = format!("{step_num}. {short_lbl}");
        let escaped_full = xml_escape(&full_text);
        let pill_w = (full_text.chars().count() as f64) * 6.4 + 18.0;

        if from_idx == to_idx {
            // Self-message loop.
            let loop_x = from_x + 48.0;
            let _ = writeln!(
                svg,
                "    <path d=\"M {from_x:.1} {:.1} L {loop_x:.1} {:.1} L {loop_x:.1} {:.1} L {:.1} {:.1}\" fill=\"none\" stroke=\"{stroke_color}\" stroke-width=\"1.8\"{dash_attr} marker-end=\"url(#{marker_id})\"/>",
                y - 10.0,
                y - 10.0,
                y + 12.0,
                from_x + 3.0,
                y + 12.0
            );
            let pill_x = loop_x + 6.0;
            let pill_y = y - 10.0;
            let _ = writeln!(
                svg,
                "    <rect x=\"{pill_x:.1}\" y=\"{pill_y:.1}\" width=\"{pill_w:.1}\" height=\"20\" rx=\"10\" fill=\"{badge_bg}\" stroke=\"{stroke_color}\" stroke-width=\"0.9\"/>"
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.8\" font-weight=\"600\" fill=\"#0f172a\">{escaped_full}</text>",
                pill_x + pill_w / 2.0,
                pill_y + 13.8
            );
        } else {
            let dir = if to_x > from_x { 1.0 } else { -1.0 };
            let end_x = to_x - dir * 3.0;
            let _ = writeln!(
                svg,
                "    <line x1=\"{from_x:.1}\" y1=\"{y:.1}\" x2=\"{end_x:.1}\" y2=\"{y:.1}\" stroke=\"{stroke_color}\" stroke-width=\"1.8\"{dash_attr} marker-end=\"url(#{marker_id})\"/>"
            );
            let mid_x = (from_x + to_x) / 2.0;
            let pill_y = y - 24.0;
            let _ = writeln!(
                svg,
                "    <rect x=\"{:.1}\" y=\"{pill_y:.1}\" width=\"{pill_w:.1}\" height=\"20\" rx=\"10\" fill=\"{badge_bg}\" stroke=\"{stroke_color}\" stroke-width=\"0.9\"/>",
                mid_x - pill_w / 2.0
            );
            let _ = writeln!(
                svg,
                "    <text x=\"{mid_x:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10.8\" font-weight=\"600\" fill=\"#0f172a\">{escaped_full}</text>",
                pill_y + 13.8
            );
        }
    }
    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

/// Default embedded (`core_m0`) target-derived stack budget in bytes (`16_384` B = 16 KiB).
pub const DEFAULT_TARGET_STACK_BUDGET_BYTES: u64 = 16_384;

/// Returns the default target-derived stack budget (`16_384` B for embedded `core_m0` tier).
pub const fn default_target_stack_budget() -> u64 {
    DEFAULT_TARGET_STACK_BUDGET_BYTES
}

/// Default label for the target-derived stack bound threshold line.
pub const DEFAULT_TARGET_STACK_BOUND_LABEL: &str = "Target-Derived Stack Bound (<= thread_stack/4)";

/// Renders a horizontal bar chart / stack-depth & fuel heatmap in native SVG
/// with a dashed red threshold line.
///
/// Each entry in `items` is `(label, primary_value, secondary_value)` — for example,
/// `(function_name, stack_bytes, fuel_cost)`.
pub fn render_bar_heatmap_svg(
    title: &str,
    items: &[(String, u64, u64)],
    redline_label: &str,
    redline_val: u64,
) -> String {
    const SVG_W: f64 = 840.0;
    const LABEL_COL_W: f64 = 200.0;
    const VALUE_COL_W: f64 = 180.0;
    const MARGIN_LEFT: f64 = 24.0;
    const MARGIN_RIGHT: f64 = 24.0;
    const HEADER_H: f64 = 58.0;
    const ROW_H: f64 = 38.0;
    const BAR_H: f64 = 20.0;
    const FOOTER_H: f64 = 64.0;

    let mut svg = String::with_capacity(BUF_CAP_4K);
    let escaped_title = xml_escape(title);
    let short_redline = truncate_label(redline_label, 52);
    let escaped_redline_lbl = xml_escape(&short_redline);

    if items.is_empty() {
        let _ = writeln!(
            svg,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 640 180\" width=\"640\" height=\"180\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
        );
        let _ = writeln!(
            svg,
            "  <rect width=\"640\" height=\"180\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"40\" text-anchor=\"middle\" font-size=\"17\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>"
        );
        let _ = writeln!(
            svg,
            "  <text x=\"320\" y=\"108\" text-anchor=\"middle\" font-size=\"13\" fill=\"#64748b\">No metrics to display</text>"
        );
        let _ = writeln!(svg, "</svg>");
        return svg;
    }

    let plot_x = MARGIN_LEFT + LABEL_COL_W;
    let plot_w = SVG_W - plot_x - VALUE_COL_W - MARGIN_RIGHT;
    let plot_top = HEADER_H + 26.0;
    let plot_h = (items.len() as f64) * ROW_H;
    let plot_bottom = plot_top + plot_h;
    let svg_h = plot_bottom + FOOTER_H;

    let max_primary = items.iter().map(|&(_, p, _)| p).max().unwrap_or(0);
    let raw_max = max_primary.max(redline_val).max(1);
    // Add 10% visual headroom so bars and redline never clip against the right border.
    let scale_max = (raw_max as f64) * 1.1;

    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {SVG_W:.1} {svg_h:.1}\" width=\"{SVG_W:.0}\" height=\"{svg_h:.0}\" font-family=\"-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif\">"
    );

    // Background & title.
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{SVG_W:.1}\" height=\"{svg_h:.1}\" rx=\"12\" fill=\"#f8fafc\" stroke=\"#e2e8f0\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"32\" text-anchor=\"middle\" font-size=\"18\" font-weight=\"700\" fill=\"#0f172a\">{escaped_title}</text>",
        SVG_W / 2.0
    );

    // Column headers.
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" font-weight=\"600\" fill=\"#64748b\">SYMBOL / UNIT</text>",
        MARGIN_LEFT,
        plot_top - 10.0
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" font-weight=\"600\" fill=\"#64748b\">STACK / FUEL</text>",
        plot_x + plot_w + 14.0,
        plot_top - 10.0
    );

    // Vertical grid lines and X-axis tick labels.
    let _ = writeln!(svg, "  <g id=\"grid\">");
    for tick in 0..=4 {
        let frac = (tick as f64) / 4.0;
        let gx = plot_x + frac * plot_w;
        let tick_val = (scale_max * frac).round() as u64;
        let _ = writeln!(
            svg,
            "    <line x1=\"{gx:.1}\" y1=\"{plot_top:.1}\" x2=\"{gx:.1}\" y2=\"{plot_bottom:.1}\" stroke=\"#e2e8f0\" stroke-width=\"1\"/>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{gx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#64748b\">{tick_val}</text>",
            plot_bottom + 16.0
        );
    }
    let _ = writeln!(svg, "  </g>");

    // Horizontal heatmap bars.
    let _ = writeln!(svg, "  <g id=\"bars\">");
    for (idx, (label, primary, secondary)) in items.iter().enumerate() {
        let row_y = plot_top + (idx as f64) * ROW_H;
        let bar_y = row_y + (ROW_H - BAR_H) / 2.0;

        let ratio = if redline_val > 0 {
            (*primary as f64) / (redline_val as f64)
        } else {
            (*primary as f64) / (max_primary.max(1) as f64)
        };

        let (bar_fill, bar_stroke, is_over) = if redline_val > 0 && *primary >= redline_val {
            ("#e11d48", "#be123c", true)
        } else if ratio >= 0.80 {
            ("#f97316", "#ea580c", false)
        } else if ratio >= 0.50 {
            ("#f59e0b", "#d97706", false)
        } else {
            ("#10b981", "#059669", false)
        };

        let bar_w = if *primary == 0 {
            0.0
        } else {
            ((*primary as f64) / scale_max * plot_w).clamp(3.0, plot_w)
        };

        let escaped_lbl = xml_escape(&truncate_label(label, 24));
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"12\" font-weight=\"600\" fill=\"#1e293b\">{escaped_lbl}</text>",
            plot_x - 12.0,
            bar_y + 14.5
        );

        // Background track.
        let _ = writeln!(
            svg,
            "    <rect x=\"{plot_x:.1}\" y=\"{bar_y:.1}\" width=\"{plot_w:.1}\" height=\"{BAR_H:.1}\" rx=\"5\" fill=\"#e2e8f0\"/>"
        );

        // Active heatmap bar.
        if bar_w > 0.0 {
            let _ = writeln!(
                svg,
                "    <rect x=\"{plot_x:.1}\" y=\"{bar_y:.1}\" width=\"{bar_w:.1}\" height=\"{BAR_H:.1}\" rx=\"5\" fill=\"{bar_fill}\" stroke=\"{bar_stroke}\" stroke-width=\"1\"/>"
            );
        }

        // Right-side metric readout (primary | fuel: secondary).
        let val_x = plot_x + plot_w + 14.0;
        let val_color = if is_over { "#be123c" } else { "#334155" };
        let _ = writeln!(
            svg,
            "    <text x=\"{val_x:.1}\" y=\"{:.1}\" font-size=\"11\" font-weight=\"600\" fill=\"{val_color}\">{primary} | fuel: {secondary}</text>",
            bar_y + 14.0
        );
    }
    let _ = writeln!(svg, "  </g>");

    // Dashed red threshold line.
    if redline_val > 0 {
        let rx = plot_x + ((redline_val as f64) / scale_max) * plot_w;
        let _ = writeln!(svg, "  <g id=\"redline\">");
        let _ = writeln!(
            svg,
            "    <line x1=\"{rx:.1}\" y1=\"{:.1}\" x2=\"{rx:.1}\" y2=\"{:.1}\" stroke=\"#dc2626\" stroke-width=\"2.2\" stroke-dasharray=\"6,4\"/>",
            plot_top - 4.0,
            plot_bottom + 4.0
        );
        let tag_text = format!("{escaped_redline_lbl} ({redline_val})");
        let tag_w = (((short_redline.chars().count() + 12) as f64) * 6.0 + 16.0).min(plot_w);
        let max_tag_x = (plot_x + plot_w - tag_w).max(plot_x);
        let tag_x = (rx - tag_w / 2.0).clamp(plot_x, max_tag_x);
        let tag_y = plot_top - 24.0;
        let _ = writeln!(
            svg,
            "    <rect x=\"{tag_x:.1}\" y=\"{tag_y:.1}\" width=\"{tag_w:.1}\" height=\"18\" rx=\"9\" fill=\"#fee2e2\" stroke=\"#dc2626\" stroke-width=\"1\"/>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" font-weight=\"700\" fill=\"#b91c1c\">{tag_text}</text>",
            tag_x + tag_w / 2.0,
            tag_y + 12.5
        );
        let _ = writeln!(svg, "  </g>");
    }

    // Bottom heatmap legend.
    let legend_y = plot_bottom + 36.0;
    let legend_entries = [
        ("#10b981", "Safe (&lt;50%)"),
        ("#f59e0b", "Elevated (50-79%)"),
        ("#f97316", "High (80-99%)"),
        ("#e11d48", "Redline (&gt;=100%)"),
    ];
    let mut lx = plot_x;
    let _ = writeln!(svg, "  <g id=\"heatmap-legend\">");
    for (color, text) in legend_entries {
        let _ = writeln!(
            svg,
            "    <rect x=\"{lx:.1}\" y=\"{legend_y:.1}\" width=\"12\" height=\"12\" rx=\"3\" fill=\"{color}\"/>"
        );
        let _ = writeln!(
            svg,
            "    <text x=\"{:.1}\" y=\"{:.1}\" font-size=\"10.5\" fill=\"#475569\">{text}</text>",
            lx + 17.0,
            legend_y + 10.0
        );
        lx += 116.0;
    }
    let _ = writeln!(svg, "  </g>");
    let _ = writeln!(svg, "</svg>");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_nodes() -> Vec<SvgNode> {
        vec![
            SvgNode {
                id: "init".to_string(),
                label: "Init".to_string(),
                sublabel: "entry state".to_string(),
                group: "state".to_string(),
            },
            SvgNode {
                id: "check".to_string(),
                label: "PolicyCheck".to_string(),
                sublabel: "SMT guard".to_string(),
                group: "verify".to_string(),
            },
            SvgNode {
                id: "ledger".to_string(),
                label: "CommitLedger".to_string(),
                sublabel: "durable write".to_string(),
                group: "ledger".to_string(),
            },
        ]
    }

    fn sample_edges() -> Vec<SvgEdge> {
        vec![
            SvgEdge {
                from: "init".to_string(),
                to: "check".to_string(),
                label: "validate".to_string(),
                dashed: false,
            },
            SvgEdge {
                from: "check".to_string(),
                to: "ledger".to_string(),
                label: "approved".to_string(),
                dashed: true,
            },
        ]
    }

    #[test]
    fn layered_svg_is_valid_and_deterministic() {
        let nodes = sample_nodes();
        let edges = sample_edges();
        let svg_a = render_layered_svg("Vault State Graph", &nodes, &edges);
        let svg_b = render_layered_svg("Vault State Graph", &nodes, &edges);

        assert_eq!(
            svg_a, svg_b,
            "layout output must be byte-for-byte deterministic"
        );
        assert!(svg_a.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\""));
        assert!(svg_a.trim_end().ends_with("</svg>"));
        assert!(svg_a.contains("<marker id=\"arrow\""));
        assert!(svg_a.contains("Vault State Graph"));
        assert!(svg_a.contains("PolicyCheck"));
        assert!(svg_a.contains("CommitLedger"));
        assert!(svg_a.contains("validate"));
        assert!(svg_a.contains("approved"));
        assert!(svg_a.contains("stroke-dasharray=\"6,4\""));
    }

    #[test]
    fn layered_svg_escapes_xml_special_characters() {
        let nodes = vec![SvgNode {
            id: "n1".to_string(),
            label: "A < B & \"C\"".to_string(),
            sublabel: "it's > 0".to_string(),
            group: "io&net".to_string(),
        }];
        let edges = vec![SvgEdge {
            from: "n1".to_string(),
            to: "n1".to_string(),
            label: "<retry & 'wait'>".to_string(),
            dashed: false,
        }];

        let svg = render_layered_svg("Title <1> & \"2\"", &nodes, &edges);
        assert!(svg.contains("Title &lt;1&gt; &amp; &quot;2&quot;"));
        assert!(svg.contains("A &lt; B &amp; &quot;C&quot;"));
        assert!(svg.contains("it&apos;s &gt; 0"));
        assert!(svg.contains("&lt;retry &amp; &apos;wait&apos;&gt;"));
        assert!(!svg.contains("<retry"));
    }

    #[test]
    fn layered_svg_handles_cycles_and_self_loops_safely() {
        let nodes = vec![
            SvgNode {
                id: "a".to_string(),
                label: "Alpha".to_string(),
                sublabel: String::new(),
                group: "state".to_string(),
            },
            SvgNode {
                id: "b".to_string(),
                label: "Beta".to_string(),
                sublabel: String::new(),
                group: "saga".to_string(),
            },
            SvgNode {
                id: "c".to_string(),
                label: "Gamma".to_string(),
                sublabel: String::new(),
                group: "error".to_string(),
            },
        ];
        let edges = vec![
            SvgEdge {
                from: "a".to_string(),
                to: "b".to_string(),
                label: "step 1".to_string(),
                dashed: false,
            },
            SvgEdge {
                from: "b".to_string(),
                to: "c".to_string(),
                label: "step 2".to_string(),
                dashed: false,
            },
            SvgEdge {
                from: "c".to_string(),
                to: "a".to_string(),
                label: "rollback".to_string(),
                dashed: true,
            },
            SvgEdge {
                from: "b".to_string(),
                to: "b".to_string(),
                label: "poll".to_string(),
                dashed: false,
            },
        ];

        let svg1 = render_layered_svg("Cyclic Saga", &nodes, &edges);
        let svg2 = render_layered_svg("Cyclic Saga", &nodes, &edges);
        assert_eq!(svg1, svg2);
        assert!(svg1.contains("Alpha"));
        assert!(svg1.contains("Beta"));
        assert!(svg1.contains("Gamma"));
        assert!(svg1.contains("rollback"));
        assert!(svg1.contains("poll"));
        assert!(svg1.contains("marker-end=\"url(#arrow-back)\""));
    }

    #[test]
    fn layered_svg_empty_input_renders_clean_placeholder() {
        let svg = render_layered_svg("Empty Graph", &[], &[]);
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\""));
        assert!(svg.contains("Empty Graph"));
        assert!(svg.contains("No nodes to display"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn sequence_svg_renders_actors_lifelines_and_numbered_steps() {
        let actors = vec![
            "Client".to_string(),
            "Coordinator".to_string(),
            "Ledger".to_string(),
        ];
        let messages = vec![
            (
                "Client".to_string(),
                "Coordinator".to_string(),
                "Transfer(100)".to_string(),
                false,
            ),
            (
                "Coordinator".to_string(),
                "Ledger".to_string(),
                "Debit & Lock".to_string(),
                false,
            ),
            (
                "Ledger".to_string(),
                "Coordinator".to_string(),
                "Compensate".to_string(),
                true,
            ),
            (
                "Coordinator".to_string(),
                "Coordinator".to_string(),
                "AuditLog".to_string(),
                false,
            ),
        ];

        let svg1 = render_sequence_svg("Saga Transfer Flow", &actors, &messages);
        let svg2 = render_sequence_svg("Saga Transfer Flow", &actors, &messages);
        assert_eq!(svg1, svg2);
        assert!(svg1.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\""));
        assert!(svg1.trim_end().ends_with("</svg>"));
        assert!(svg1.contains("id=\"lifelines\""));
        assert!(svg1.contains("stroke-dasharray=\"6,5\""));
        assert!(svg1.contains("1. Transfer(100)"));
        assert!(svg1.contains("2. Debit &amp; Lock"));
        assert!(svg1.contains("3. Compensate"));
        assert!(svg1.contains("4. AuditLog"));
        assert!(svg1.contains("marker-end=\"url(#seq-arrow-dashed)\""));
    }

    #[test]
    fn bar_heatmap_svg_renders_redline_and_heat_levels() {
        let items = vec![
            ("parse_header".to_string(), 4_096, 120),
            ("verify_proof".to_string(), 11_200, 840),
            ("execute_saga".to_string(), 14_500, 1_950),
            ("overflow_frame".to_string(), 18_432, 4_200),
        ];

        let svg1 = render_bar_heatmap_svg(
            "Stack Depth & Fuel Heatmap",
            &items,
            DEFAULT_TARGET_STACK_BOUND_LABEL,
            default_target_stack_budget(),
        );
        let svg2 = render_bar_heatmap_svg(
            "Stack Depth & Fuel Heatmap",
            &items,
            DEFAULT_TARGET_STACK_BOUND_LABEL,
            default_target_stack_budget(),
        );

        assert_eq!(svg1, svg2);
        assert!(svg1.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\""));
        assert!(svg1.trim_end().ends_with("</svg>"));
        assert!(svg1.contains("Stack Depth &amp; Fuel Heatmap"));
        assert!(svg1.contains("Target-Derived Stack Bound (&lt;= thread_stack/4) (16384)"));
        assert!(svg1.contains("stroke=\"#dc2626\""));
        assert!(svg1.contains("stroke-dasharray=\"6,4\""));
        assert!(svg1.contains("18432 | fuel: 4200"));
        assert!(svg1.contains("fill=\"#10b981\""));
        assert!(svg1.contains("fill=\"#e11d48\""));
    }

    #[test]
    fn bar_heatmap_svg_handles_empty_and_zero_redline() {
        let empty_svg = render_bar_heatmap_svg("Empty Heatmap", &[], "Redline", 1024);
        assert!(empty_svg.contains("No metrics to display"));

        let zero_redline_svg =
            render_bar_heatmap_svg("No Redline", &[("fn_a".to_string(), 256, 10)], "None", 0);
        assert!(zero_redline_svg.contains("fn_a"));
        assert!(!zero_redline_svg.contains("id=\"redline\""));
        assert!(!zero_redline_svg.contains("NaN"));
    }
}
