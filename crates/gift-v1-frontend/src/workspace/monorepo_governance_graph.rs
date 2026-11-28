// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SCALE-MONOREPO-GOVERNANCE)

//! Wave Horizon Track 3: Monorepo 4-Tier Visibility, Package Acyclicity & MVS
//! Diamond Dependency Governance (`@spec(SCALE-MONOREPO-GOVERNANCE)`).
//!
//! Deterministic, integer-only, zero-unsafe monorepo governance engine designed
//! for multi-thousand-engineer Gift workspaces:
//!
//!
//!   **4-Tier Visibility Lattice** (`VisibilityTier::{Private, Package,
//!    Workspace, Public}`): Enforces strict symbol-boundary access control via
//!    [`check_symbol_visibility`] with diagnostic code `E-VIS-DENIED`.
//!
//!   **Iterative Tarjan SCC Package Acyclicity** ([`verify_package_dag_acyclic`]):
//!    Detects every cyclic strongly connected component (including self-loops)
//!    in `O(V + E)` time without recursion-depth overflow (`E-PKG-CYCLE`),
//!    computes canonical topological build order when acyclic, and synthesizes
//!    exact minimal cycle-breaking edge sets (minimum feedback arc set for
//!    bounded SCCs, inclusion-minimal verified fallback for dense tangles).
//!
//!   **Deterministic Minimal Version Selection (MVS)** ([`resolve_mvs_diamond_deps`]):
//!    Resolves diamond dependency graphs in a single deterministic `O(V + E)`
//!    pass by selecting the highest minimum-required [`SemVer`] per package
//!    while fail-closing on incompatible major versions (`E-DEP-MAJOR-CONFLICT`).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Diagnostic code emitted when a caller violates a symbol's 4-tier visibility boundary.
pub const DIAG_VIS_DENIED: &str = "E-VIS-DENIED";

/// Diagnostic code emitted when the workspace package dependency graph contains a cycle.
pub const DIAG_PKG_CYCLE: &str = "E-PKG-CYCLE";

/// Diagnostic code emitted when diamond dependencies require incompatible major versions.
pub const DIAG_DEP_MAJOR_CONFLICT: &str = "E-DEP-MAJOR-CONFLICT";

/// Domain-separation tag for canonical SHA-256 digests of [`PackageDagReport`].
pub const MONOREPO_GOVERNANCE_DOMAIN: &[u8] = b"gift.scale.monorepo_governance_graph.v1\0";

/// Maximum internal SCC edge count eligible for exhaustive exact MFAS search
/// before switching to the verified inclusion-minimal greedy fallback.
const EXACT_MFAS_MAX_EDGES: usize = 16;

/// Maximum exact MFAS search cardinality attempted during iterative deepening.
const EXACT_MFAS_MAX_K: usize = 4;

/// Deterministic step budget for exact MFAS branch exploration per SCC.
const EXACT_MFAS_STEP_BUDGET: usize = 8192;

// ============================================================================
// 1. 4-Tier Monorepo Visibility Lattice
// ============================================================================

/// Four-tier monotonic visibility lattice for monorepo symbols:
/// `Private < Package < Workspace < Public`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum VisibilityTier {
    /// Strictly local to the defining module; never accessible across module boundaries.
    Private,
    /// Accessible to modules within the same package and workspace.
    Package,
    /// Accessible to any package within the same workspace.
    Workspace,
    /// Exported across all packages and workspaces.
    Public,
}

impl VisibilityTier {
    /// Returns the canonical lowercase identifier for this visibility tier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Package => "package",
            Self::Workspace => "workspace",
            Self::Public => "public",
        }
    }
}

impl fmt::Display for VisibilityTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Checks whether a caller in `(caller_pkg, caller_ws)` may access a target
/// symbol in `(target_pkg, target_ws)` declared with visibility `vis`.
///
/// Rules:
///
///   [`VisibilityTier::Public`]: always permitted.
///
///   [`VisibilityTier::Workspace`]: permitted iff `caller_ws == target_ws`.
///
///   [`VisibilityTier::Package`]: permitted iff `caller_ws == target_ws && caller_pkg == target_pkg`.
///
///   [`VisibilityTier::Private`]: always denied across symbol-export boundaries (`E-VIS-DENIED`).
pub fn check_symbol_visibility(
    caller_pkg: &str,
    caller_ws: &str,
    target_pkg: &str,
    target_ws: &str,
    vis: VisibilityTier,
) -> Result<(), String> {
    match vis {
        VisibilityTier::Public => Ok(()),
        VisibilityTier::Workspace => {
            if caller_ws == target_ws {
                Ok(())
            } else {
                Err(format!(
                    "{DIAG_VIS_DENIED}: symbol in '{target_ws}::{target_pkg}' has visibility \
                     'workspace', which is not accessible from workspace '{caller_ws}' \
                     (package '{caller_pkg}')"
                ))
            }
        }
        VisibilityTier::Package => {
            if caller_ws == target_ws && caller_pkg == target_pkg {
                Ok(())
            } else {
                Err(format!(
                    "{DIAG_VIS_DENIED}: symbol in '{target_ws}::{target_pkg}' has visibility \
                     'package', which is not accessible from '{caller_ws}::{caller_pkg}'"
                ))
            }
        }
        VisibilityTier::Private => Err(format!(
            "{DIAG_VIS_DENIED}: symbol in '{target_ws}::{target_pkg}' has visibility \
             'private' and cannot be accessed across module boundaries from \
             '{caller_ws}::{caller_pkg}'"
        )),
    }
}

/// Module-aware visibility check extending [`check_symbol_visibility`] so
/// [`VisibilityTier::Private`] symbols remain accessible strictly within their
/// own `(workspace, package, module)` tuple.
pub fn check_module_symbol_visibility(
    caller_mod: &str,
    caller_pkg: &str,
    caller_ws: &str,
    target_mod: &str,
    target_pkg: &str,
    target_ws: &str,
    vis: VisibilityTier,
) -> Result<(), String> {
    if vis == VisibilityTier::Private {
        if caller_ws == target_ws && caller_pkg == target_pkg && caller_mod == target_mod {
            return Ok(());
        }
        return Err(format!(
            "{DIAG_VIS_DENIED}: private symbol in '{target_ws}::{target_pkg}::{target_mod}' \
             is not accessible from '{caller_ws}::{caller_pkg}::{caller_mod}'"
        ));
    }
    check_symbol_visibility(caller_pkg, caller_ws, target_pkg, target_ws, vis)
}

// ============================================================================
// 2. Package DAG Acyclicity & Minimal Cycle-Breaking Edge Governance
// ============================================================================

/// A single directed package dependency edge `(from_pkg -> to_pkg)` recommended
/// for removal to eliminate a package dependency cycle.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CycleBreakEdge {
    /// Package declaring the dependency edge.
    pub from_pkg: String,
    /// Target package depended upon.
    pub to_pkg: String,
    /// Number of packages in the cyclic SCC broken by this edge set.
    pub scc_package_count: usize,
    /// Human-readable rationale for why removing this edge breaks the cycle.
    pub reason: String,
}

/// A strongly connected component in the package graph that contains at least
/// one directed cycle (either `packages.len() > 1` or a self-loop).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PackageCycleGroup {
    /// Lexicographically sorted package names participating in this cycle group.
    pub packages: Vec<String>,
    /// All directed dependency edges `(from_pkg, to_pkg)` internal to this SCC.
    pub internal_edges: Vec<(String, String)>,
    /// Exact minimal (or verified inclusion-minimal) set of edges whose removal
    /// renders this SCC acyclic.
    pub suggested_break_edges: Vec<CycleBreakEdge>,
    /// Stable diagnostic string prefixed with `E-PKG-CYCLE`.
    pub diagnostic: String,
}

/// Deterministic acyclicity and governance report for a monorepo package DAG.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageDagReport {
    /// `true` iff the package dependency graph contains zero cycles and zero self-loops.
    pub is_acyclic: bool,
    /// Total distinct packages present in the graph (keys plus referenced dependencies).
    pub total_packages: usize,
    /// Total directed dependency edges in the graph.
    pub total_edges: usize,
    /// Canonical dependency-first topological build order when acyclic; empty when cyclic.
    pub topological_order: Vec<String>,
    /// All cyclic strongly connected components discovered by Tarjan's algorithm.
    pub cycles: Vec<PackageCycleGroup>,
    /// Flattened, deterministically ordered minimal cycle-breaking edge suggestions.
    pub suggested_break_edges: Vec<CycleBreakEdge>,
    /// Deterministic list of `E-PKG-CYCLE` diagnostics; empty when acyclic.
    pub diagnostics: Vec<String>,
    /// Canonical SHA-256 hex digest of this report.
    pub report_digest_hex: String,
}

/// Verifies that the workspace package dependency graph `pkg_deps`
/// (`pkg -> set of dependencies`) is acyclic using iterative Tarjan SCC.
///
///
///   When acyclic, computes the canonical dependency-first topological order
///   (dependencies appear before dependents; ties broken lexicographically).
///
///   When cyclic, emits `E-PKG-CYCLE` diagnostics for every cyclic SCC along
///   with exact minimal cycle-breaking edge suggestions.
pub fn verify_package_dag_acyclic(
    pkg_deps: &BTreeMap<String, BTreeSet<String>>,
) -> PackageDagReport {
    let mut all_nodes = BTreeSet::new();
    let mut total_edges = 0usize;

    for (pkg, deps) in pkg_deps {
        all_nodes.insert(pkg.clone());
        total_edges += deps.len();
        for dep in deps {
            all_nodes.insert(dep.clone());
        }
    }

    let id_to_node: Vec<String> = all_nodes.into_iter().collect();
    let mut node_to_id: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, name) in id_to_node.iter().enumerate() {
        node_to_id.insert(name.clone(), idx);
    }

    let node_count = id_to_node.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    for (pkg, deps) in pkg_deps {
        if let Some(&u) = node_to_id.get(pkg) {
            for dep in deps {
                if let Some(&v) = node_to_id.get(dep) {
                    adj[u].push(v);
                }
            }
        }
    }

    let raw_sccs = tarjan_scc_iterative(node_count, &adj);

    let mut cycles: Vec<PackageCycleGroup> = Vec::new();
    for mut comp in raw_sccs {
        comp.sort_unstable();
        let is_cyclic = if comp.len() > 1 {
            true
        } else if comp.len() == 1 {
            let u = comp[0];
            adj[u].binary_search(&u).is_ok()
        } else {
            false
        };

        if !is_cyclic {
            continue;
        }

        let comp_set: BTreeSet<usize> = comp.iter().copied().collect();
        let mut local_id: BTreeMap<usize, usize> = BTreeMap::new();
        for (local_idx, &global_idx) in comp.iter().enumerate() {
            local_id.insert(global_idx, local_idx);
        }

        let mut local_edges: Vec<(usize, usize)> = Vec::new();
        let mut internal_edges: Vec<(String, String)> = Vec::new();
        for &u in &comp {
            for &v in &adj[u] {
                if comp_set.contains(&v)
                    && let (Some(&lu), Some(&lv)) = (local_id.get(&u), local_id.get(&v))
                {
                    local_edges.push((lu, lv));
                    internal_edges.push((id_to_node[u].clone(), id_to_node[v].clone()));
                }
            }
        }

        let break_indices = compute_minimal_feedback_arcs(comp.len(), &local_edges);
        let packages: Vec<String> = comp.iter().map(|&u| id_to_node[u].clone()).collect();
        let scc_package_count = packages.len();

        let mut group_break_edges: Vec<CycleBreakEdge> = Vec::with_capacity(break_indices.len());
        for edge_idx in break_indices {
            let (from_pkg, to_pkg) = internal_edges[edge_idx].clone();
            let reason = if from_pkg == to_pkg {
                format!("Remove self-dependency '{from_pkg} -> {to_pkg}'")
            } else {
                format!(
                    "Remove dependency '{from_pkg} -> {to_pkg}' to break {scc_package_count}-package SCC"
                )
            };
            group_break_edges.push(CycleBreakEdge {
                from_pkg,
                to_pkg,
                scc_package_count,
                reason,
            });
        }
        group_break_edges.sort();

        let break_summary: Vec<String> = group_break_edges
            .iter()
            .map(|e| format!("{} -> {}", e.from_pkg, e.to_pkg))
            .collect();
        let diagnostic = format!(
            "{DIAG_PKG_CYCLE}: circular package dependency among [{}]; minimal break set: [{}]",
            packages.join(", "),
            break_summary.join(", ")
        );

        cycles.push(PackageCycleGroup {
            packages,
            internal_edges,
            suggested_break_edges: group_break_edges,
            diagnostic,
        });
    }

    cycles.sort();

    let is_acyclic = cycles.is_empty();
    let topological_order = if is_acyclic {
        canonical_dependency_first_topo_order(node_count, &adj, &id_to_node)
    } else {
        Vec::new()
    };

    let mut suggested_break_edges: Vec<CycleBreakEdge> = Vec::new();
    let mut diagnostics: Vec<String> = Vec::new();
    for group in &cycles {
        for edge in &group.suggested_break_edges {
            suggested_break_edges.push(edge.clone());
        }
        diagnostics.push(group.diagnostic.clone());
    }
    suggested_break_edges.sort();

    let report_digest_hex = compute_dag_report_digest(
        is_acyclic,
        node_count,
        total_edges,
        &topological_order,
        &cycles,
    );

    PackageDagReport {
        is_acyclic,
        total_packages: node_count,
        total_edges,
        topological_order,
        cycles,
        suggested_break_edges,
        diagnostics,
        report_digest_hex,
    }
}

/// Iterative Tarjan's strongly connected components algorithm in `O(V + E)` time
/// and `O(V)` heap space (zero recursion stack risk on deep monorepo chains).
fn tarjan_scc_iterative(node_count: usize, adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut index_counter = 0usize;
    let mut indices: Vec<Option<usize>> = vec![None; node_count];
    let mut lowlink: Vec<usize> = vec![0; node_count];
    let mut on_stack: Vec<bool> = vec![false; node_count];
    let mut tarjan_stack: Vec<usize> = Vec::new();
    let mut call_stack: Vec<(usize, usize)> = Vec::new();
    let mut sccs: Vec<Vec<usize>> = Vec::new();

    for start in 0..node_count {
        if indices[start].is_some() {
            continue;
        }

        indices[start] = Some(index_counter);
        lowlink[start] = index_counter;
        index_counter += 1;
        tarjan_stack.push(start);
        on_stack[start] = true;
        call_stack.push((start, 0));

        while let Some((v, next_idx)) = call_stack.pop() {
            if next_idx < adj[v].len() {
                let w = adj[v][next_idx];
                call_stack.push((v, next_idx + 1));

                if indices[w].is_none() {
                    indices[w] = Some(index_counter);
                    lowlink[w] = index_counter;
                    index_counter += 1;
                    tarjan_stack.push(w);
                    on_stack[w] = true;
                    call_stack.push((w, 0));
                } else if on_stack[w]
                    && let Some(w_idx) = indices[w]
                    && w_idx < lowlink[v]
                {
                    lowlink[v] = w_idx;
                }
            } else {
                if indices[v] == Some(lowlink[v]) {
                    let mut component = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        component.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(component);
                }
                if let Some(&(parent, _)) = call_stack.last()
                    && lowlink[v] < lowlink[parent]
                {
                    lowlink[parent] = lowlink[v];
                }
            }
        }
    }

    sccs
}

/// Computes canonical dependency-first topological order via Kahn's algorithm:
/// if `u` depends on `v` (`v` in `adj[u]`), then `v` appears before `u`.
fn canonical_dependency_first_topo_order(
    node_count: usize,
    adj: &[Vec<usize>],
    id_to_node: &[String],
) -> Vec<String> {
    let mut unmet_deps = vec![0usize; node_count];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); node_count];

    for (u, deps) in adj.iter().enumerate() {
        unmet_deps[u] = deps.len();
        for &dep in deps {
            dependents[dep].push(u);
        }
    }

    let mut ready = BTreeSet::new();
    for (u, &count) in unmet_deps.iter().enumerate() {
        if count == 0 {
            ready.insert(u);
        }
    }

    let mut order = Vec::with_capacity(node_count);
    while let Some(u) = ready.pop_first() {
        order.push(id_to_node[u].clone());
        for &dependent in &dependents[u] {
            unmet_deps[dependent] -= 1;
            if unmet_deps[dependent] == 0 {
                ready.insert(dependent);
            }
        }
    }

    order
}

/// Checks whether a directed subgraph with `excluded_mask[i] == true` edges
/// removed is acyclic using Kahn's algorithm in `O(V + E)`.
fn is_subgraph_acyclic(
    node_count: usize,
    edges: &[(usize, usize)],
    excluded_mask: &[bool],
) -> bool {
    let mut in_degree = vec![0usize; node_count];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); node_count];

    for (edge_idx, &(u, v)) in edges.iter().enumerate() {
        if excluded_mask[edge_idx] {
            continue;
        }
        adj[u].push(v);
        in_degree[v] += 1;
    }

    let mut ready = BTreeSet::new();
    for (u, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            ready.insert(u);
        }
    }

    let mut visited = 0usize;
    while let Some(u) = ready.pop_first() {
        visited += 1;
        for &v in &adj[u] {
            in_degree[v] -= 1;
            if in_degree[v] == 0 {
                ready.insert(v);
            }
        }
    }

    visited == node_count
}

/// Recursive exact subset search for a feedback arc set of exact cardinality `target_k`.
fn search_exact_feedback_arcs(
    node_count: usize,
    edges: &[(usize, usize)],
    candidate_indices: &[usize],
    target_k: usize,
    start_pos: usize,
    chosen: &mut Vec<usize>,
    excluded_mask: &mut [bool],
    steps_remaining: &mut usize,
) -> bool {
    if *steps_remaining == 0 {
        return false;
    }
    if chosen.len() == target_k {
        *steps_remaining -= 1;
        return is_subgraph_acyclic(node_count, edges, excluded_mask);
    }
    let needed = target_k - chosen.len();
    if start_pos + needed > candidate_indices.len() {
        return false;
    }

    for pos in start_pos..=(candidate_indices.len() - needed) {
        if *steps_remaining == 0 {
            return false;
        }
        let edge_idx = candidate_indices[pos];
        excluded_mask[edge_idx] = true;
        chosen.push(edge_idx);
        if search_exact_feedback_arcs(
            node_count,
            edges,
            candidate_indices,
            target_k,
            pos + 1,
            chosen,
            excluded_mask,
            steps_remaining,
        ) {
            return true;
        }
        chosen.pop();
        excluded_mask[edge_idx] = false;
    }

    false
}

/// Computes an exact minimal feedback arc set for bounded SCCs and a verified
/// inclusion-minimal feedback arc set for dense SCCs.
fn compute_minimal_feedback_arcs(node_count: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut excluded_mask = vec![false; edges.len()];
    let mut forced: Vec<usize> = Vec::new();
    let mut candidates: Vec<usize> = Vec::new();

    for (idx, &(u, v)) in edges.iter().enumerate() {
        if u == v {
            excluded_mask[idx] = true;
            forced.push(idx);
        } else {
            candidates.push(idx);
        }
    }

    if is_subgraph_acyclic(node_count, edges, &excluded_mask) {
        return forced;
    }

    // Order candidates so back-edges (u > v) are considered first during ties,
    // preferring cycle-closing edges in canonical lexicographic order.
    candidates.sort_by(|&a, &b| {
        let (au, av) = edges[a];
        let (bu, bv) = edges[b];
        let a_is_back = au > av;
        let b_is_back = bu > bv;
        b_is_back.cmp(&a_is_back).then_with(|| a.cmp(&b))
    });

    // Always try exact k = 1 regardless of SCC size (fast O(|E| * (|V| + |E|))).
    let mut chosen: Vec<usize> = Vec::new();
    let mut steps = EXACT_MFAS_STEP_BUDGET;
    if search_exact_feedback_arcs(
        node_count,
        edges,
        &candidates,
        1,
        0,
        &mut chosen,
        &mut excluded_mask,
        &mut steps,
    ) {
        forced.extend(chosen);
        forced.sort_unstable();
        return forced;
    }

    // For bounded SCCs, run exact iterative-deepening search up to EXACT_MFAS_MAX_K.
    if candidates.len() <= EXACT_MFAS_MAX_EDGES {
        let max_k = candidates.len().min(EXACT_MFAS_MAX_K);
        for k in 2..=max_k {
            chosen.clear();
            let mut k_steps = EXACT_MFAS_STEP_BUDGET;
            if search_exact_feedback_arcs(
                node_count,
                edges,
                &candidates,
                k,
                0,
                &mut chosen,
                &mut excluded_mask,
                &mut k_steps,
            ) {
                forced.extend(chosen);
                forced.sort_unstable();
                return forced;
            }
        }
    }

    // Deterministic greedy fallback: repeatedly remove the highest-degree
    // remaining edge until acyclic, then prune to guarantee inclusion-minimality.
    let mut greedy_chosen: Vec<usize> = Vec::new();
    while !is_subgraph_acyclic(node_count, edges, &excluded_mask) {
        let mut in_deg = vec![0usize; node_count];
        let mut out_deg = vec![0usize; node_count];
        for (idx, &(u, v)) in edges.iter().enumerate() {
            if !excluded_mask[idx] {
                out_deg[u] += 1;
                in_deg[v] += 1;
            }
        }

        let mut best_edge: Option<usize> = None;
        let mut best_score = 0usize;
        for &idx in &candidates {
            if excluded_mask[idx] {
                continue;
            }
            let (u, v) = edges[idx];
            let score = in_deg[u] + out_deg[v] + 1;
            if score > best_score {
                best_score = score;
                best_edge = Some(idx);
            }
        }

        match best_edge {
            Some(idx) => {
                excluded_mask[idx] = true;
                greedy_chosen.push(idx);
            }
            None => break,
        }
    }

    // Inclusion-minimality pruning pass: restore any edge that is not strictly
    // required to keep the subgraph acyclic.
    let mut minimal_extra: Vec<usize> = Vec::new();
    for &idx in greedy_chosen.iter().rev() {
        excluded_mask[idx] = false;
        if is_subgraph_acyclic(node_count, edges, &excluded_mask) {
            continue;
        }
        excluded_mask[idx] = true;
        minimal_extra.push(idx);
    }

    forced.extend(minimal_extra);
    forced.sort_unstable();
    forced
}

/// Computes a canonical SHA-256 hex digest over the structured DAG report fields.
fn compute_dag_report_digest(
    is_acyclic: bool,
    total_packages: usize,
    total_edges: usize,
    topological_order: &[String],
    cycles: &[PackageCycleGroup],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(MONOREPO_GOVERNANCE_DOMAIN);
    hasher.update([u8::from(is_acyclic)]);
    hasher.update((total_packages as u64).to_le_bytes());
    hasher.update((total_edges as u64).to_le_bytes());

    hasher.update((topological_order.len() as u64).to_le_bytes());
    for pkg in topological_order {
        hasher.update((pkg.len() as u64).to_le_bytes());
        hasher.update(pkg.as_bytes());
    }

    hasher.update((cycles.len() as u64).to_le_bytes());
    for group in cycles {
        hasher.update((group.packages.len() as u64).to_le_bytes());
        for pkg in &group.packages {
            hasher.update((pkg.len() as u64).to_le_bytes());
            hasher.update(pkg.as_bytes());
        }
        hasher.update((group.suggested_break_edges.len() as u64).to_le_bytes());
        for edge in &group.suggested_break_edges {
            hasher.update((edge.from_pkg.len() as u64).to_le_bytes());
            hasher.update(edge.from_pkg.as_bytes());
            hasher.update((edge.to_pkg.len() as u64).to_le_bytes());
            hasher.update(edge.to_pkg.as_bytes());
        }
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let hi = byte >> 4;
        let lo = byte & 0x0f;
        hex.push(nibble_to_hex(hi));
        hex.push(nibble_to_hex(lo));
    }
    hex
}

const fn nibble_to_hex(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'a' + (nibble - 10)) as char,
        _ => '0',
    }
}

// ============================================================================
// 3. Minimal Version Selection (MVS) & Diamond Dependency Governance
// ============================================================================

/// Pure-integer semantic version triple (`major.minor.patch`) with total
/// lexicographic ordering for deterministic Minimal Version Selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Constructs a new semantic version triple.
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Parses a strict `MAJOR.MINOR.PATCH` string using integer-only parsing.
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut parts = input.split('.');
        let major_str = parts
            .next()
            .ok_or_else(|| format!("invalid SemVer '{input}': missing major component"))?;
        let minor_str = parts
            .next()
            .ok_or_else(|| format!("invalid SemVer '{input}': missing minor component"))?;
        let patch_str = parts
            .next()
            .ok_or_else(|| format!("invalid SemVer '{input}': missing patch component"))?;
        if parts.next().is_some() {
            return Err(format!(
                "invalid SemVer '{input}': expected exactly 3 dot-separated components"
            ));
        }

        let major = major_str
            .parse::<u64>()
            .map_err(|_| format!("invalid SemVer '{input}': invalid major '{major_str}'"))?;
        let minor = minor_str
            .parse::<u64>()
            .map_err(|_| format!("invalid SemVer '{input}': invalid minor '{minor_str}'"))?;
        let patch = patch_str
            .parse::<u64>()
            .map_err(|_| format!("invalid SemVer '{input}': invalid patch '{patch_str}'"))?;

        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Resolves diamond dependencies deterministically in `O(V + E)` using Minimal
/// Version Selection (MVS) with strict major-version compatibility checking.
///
///
///   `requirements` maps each requesting package name to its list of
///   `(dependency_pkg, minimum_required_version)` requirements.
///
///   For every dependency package, MVS selects the **maximum** of all declared
///   minimum versions (the smallest version that simultaneously satisfies every
///   requester).
///
///   If any dependency package is required at two or more distinct major
///   versions, resolution fails closed and returns `Err(diagnostics)` where
///   every conflict is reported with `E-DEP-MAJOR-CONFLICT` in canonical
///   lexicographic order.
pub fn resolve_mvs_diamond_deps(
    requirements: &BTreeMap<String, Vec<(String, SemVer)>>,
) -> Result<BTreeMap<String, SemVer>, Vec<String>> {
    // dep_pkg -> (major -> (max_ver_for_major, canonical_requester_name))
    let mut by_dep: BTreeMap<String, BTreeMap<u64, (SemVer, String)>> = BTreeMap::new();

    for (requester, req_list) in requirements {
        for (dep_pkg, req_ver) in req_list {
            let major_map = by_dep.entry(dep_pkg.clone()).or_default();
            match major_map.get_mut(&req_ver.major) {
                Some((best_ver, best_requester)) => {
                    if *req_ver > *best_ver
                        || (*req_ver == *best_ver && requester.as_str() < best_requester.as_str())
                    {
                        *best_ver = *req_ver;
                        *best_requester = requester.clone();
                    }
                }
                None => {
                    major_map.insert(req_ver.major, (*req_ver, requester.clone()));
                }
            }
        }
    }

    let mut resolved: BTreeMap<String, SemVer> = BTreeMap::new();
    let mut conflicts: Vec<String> = Vec::new();

    for (dep_pkg, major_map) in by_dep {
        if major_map.len() > 1 {
            let entries: Vec<String> = major_map
                .iter()
                .map(|(major, (ver, req))| format!("major {major} ({ver} via '{req}')"))
                .collect();
            conflicts.push(format!(
                "{DIAG_DEP_MAJOR_CONFLICT}: incompatible major versions requested for \
                 dependency '{dep_pkg}': {}",
                entries.join(" vs ")
            ));
        } else if let Some((_major, (selected_ver, _req))) = major_map.into_iter().next() {
            resolved.insert(dep_pkg, selected_ver);
        }
    }

    if conflicts.is_empty() {
        Ok(resolved)
    } else {
        Err(conflicts)
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_break_edges(
        pkg_deps: &BTreeMap<String, BTreeSet<String>>,
        breaks: &[CycleBreakEdge],
    ) -> BTreeMap<String, BTreeSet<String>> {
        let mut pruned = pkg_deps.clone();
        for edge in breaks {
            if let Some(deps) = pruned.get_mut(&edge.from_pkg) {
                deps.remove(&edge.to_pkg);
            }
        }
        pruned
    }

    #[test]
    fn test_visibility_4_tier_lattice_matrix() {
        // Public is always allowed across packages and workspaces.
        assert!(
            check_symbol_visibility(
                "pkg_a",
                "ws_alpha",
                "pkg_b",
                "ws_beta",
                VisibilityTier::Public
            )
            .is_ok()
        );

        // Workspace allows same-workspace cross-package, denies cross-workspace.
        assert!(
            check_symbol_visibility(
                "pkg_a",
                "ws_core",
                "pkg_b",
                "ws_core",
                VisibilityTier::Workspace
            )
            .is_ok()
        );
        let ws_err = check_symbol_visibility(
            "pkg_a",
            "ws_other",
            "pkg_b",
            "ws_core",
            VisibilityTier::Workspace,
        )
        .expect_err("cross-workspace access to Workspace symbol must fail");
        assert!(ws_err.starts_with(DIAG_VIS_DENIED));

        // Package allows same-package + same-workspace, denies cross-package and cross-workspace.
        assert!(
            check_symbol_visibility(
                "pkg_a",
                "ws_core",
                "pkg_a",
                "ws_core",
                VisibilityTier::Package
            )
            .is_ok()
        );
        let pkg_err = check_symbol_visibility(
            "pkg_b",
            "ws_core",
            "pkg_a",
            "ws_core",
            VisibilityTier::Package,
        )
        .expect_err("cross-package access to Package symbol must fail");
        assert!(pkg_err.starts_with(DIAG_VIS_DENIED));
        let same_name_diff_ws = check_symbol_visibility(
            "pkg_a",
            "ws_other",
            "pkg_a",
            "ws_core",
            VisibilityTier::Package,
        )
        .expect_err("same package name in different workspace must fail");
        assert!(same_name_diff_ws.starts_with(DIAG_VIS_DENIED));

        // Private is always denied at cross-module symbol boundary.
        let priv_err = check_symbol_visibility(
            "pkg_a",
            "ws_core",
            "pkg_a",
            "ws_core",
            VisibilityTier::Private,
        )
        .expect_err("cross-module access to Private symbol must fail");
        assert!(priv_err.starts_with(DIAG_VIS_DENIED));

        // Lattice ordering invariant.
        assert!(VisibilityTier::Private < VisibilityTier::Package);
        assert!(VisibilityTier::Package < VisibilityTier::Workspace);
        assert!(VisibilityTier::Workspace < VisibilityTier::Public);
    }

    #[test]
    fn test_module_visibility_private_same_module_only() {
        assert!(
            check_module_symbol_visibility(
                "ledger",
                "billing",
                "ws_fin",
                "ledger",
                "billing",
                "ws_fin",
                VisibilityTier::Private
            )
            .is_ok()
        );

        let sibling_err = check_module_symbol_visibility(
            "invoice",
            "billing",
            "ws_fin",
            "ledger",
            "billing",
            "ws_fin",
            VisibilityTier::Private,
        )
        .expect_err("sibling module cannot access private symbol");
        assert!(sibling_err.starts_with(DIAG_VIS_DENIED));
    }

    #[test]
    fn test_package_dag_acyclic_canonical_topo_order() {
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        deps.insert(
            "app".to_string(),
            BTreeSet::from(["auth".to_string(), "billing".to_string()]),
        );
        deps.insert("auth".to_string(), BTreeSet::from(["core".to_string()]));
        deps.insert("billing".to_string(), BTreeSet::from(["core".to_string()]));
        deps.insert("core".to_string(), BTreeSet::from(["base".to_string()]));
        deps.insert("base".to_string(), BTreeSet::new());

        let report = verify_package_dag_acyclic(&deps);
        assert!(report.is_acyclic);
        assert_eq!(report.total_packages, 5);
        assert_eq!(report.total_edges, 5);
        assert!(report.cycles.is_empty());
        assert!(report.suggested_break_edges.is_empty());
        assert!(report.diagnostics.is_empty());
        assert_eq!(
            report.topological_order,
            vec!["base", "core", "auth", "billing", "app"]
        );
        assert_eq!(report.report_digest_hex.len(), 64);
    }

    #[test]
    fn test_package_dag_simple_cycle_and_self_loop() {
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        deps.insert("pkg_a".to_string(), BTreeSet::from(["pkg_b".to_string()]));
        deps.insert("pkg_b".to_string(), BTreeSet::from(["pkg_c".to_string()]));
        deps.insert("pkg_c".to_string(), BTreeSet::from(["pkg_a".to_string()]));
        deps.insert("solo".to_string(), BTreeSet::from(["solo".to_string()]));

        let report = verify_package_dag_acyclic(&deps);
        assert!(!report.is_acyclic);
        assert!(report.topological_order.is_empty());
        assert_eq!(report.cycles.len(), 2);
        assert_eq!(report.suggested_break_edges.len(), 2);
        for diag in &report.diagnostics {
            assert!(diag.starts_with(DIAG_PKG_CYCLE));
        }

        // Removing the suggested minimal break set must make the graph strictly acyclic.
        let repaired = apply_break_edges(&deps, &report.suggested_break_edges);
        let repaired_report = verify_package_dag_acyclic(&repaired);
        assert!(repaired_report.is_acyclic);
        assert_eq!(repaired_report.total_packages, 4);
    }

    #[test]
    fn test_package_dag_shared_return_edge_exact_minimal_break() {
        // Two overlapping cycles sharing the single return edge `d -> a`:
        // a -> b -> d -> a  and  a -> c -> d -> a.
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        deps.insert(
            "a".to_string(),
            BTreeSet::from(["b".to_string(), "c".to_string()]),
        );
        deps.insert("b".to_string(), BTreeSet::from(["d".to_string()]));
        deps.insert("c".to_string(), BTreeSet::from(["d".to_string()]));
        deps.insert("d".to_string(), BTreeSet::from(["a".to_string()]));

        let report = verify_package_dag_acyclic(&deps);
        assert!(!report.is_acyclic);
        assert_eq!(report.cycles.len(), 1);
        assert_eq!(report.suggested_break_edges.len(), 1);
        assert_eq!(report.suggested_break_edges[0].from_pkg, "d");
        assert_eq!(report.suggested_break_edges[0].to_pkg, "a");

        let repaired = apply_break_edges(&deps, &report.suggested_break_edges);
        assert!(verify_package_dag_acyclic(&repaired).is_acyclic);
    }

    #[test]
    fn test_package_dag_figure_eight_requires_two_break_edges() {
        // Two edge-disjoint cycles sharing only vertex `hub`:
        // hub -> left -> hub  and  hub -> right -> hub.
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        deps.insert(
            "hub".to_string(),
            BTreeSet::from(["left".to_string(), "right".to_string()]),
        );
        deps.insert("left".to_string(), BTreeSet::from(["hub".to_string()]));
        deps.insert("right".to_string(), BTreeSet::from(["hub".to_string()]));

        let report = verify_package_dag_acyclic(&deps);
        assert!(!report.is_acyclic);
        assert_eq!(report.cycles.len(), 1);
        assert_eq!(report.suggested_break_edges.len(), 2);

        let repaired = apply_break_edges(&deps, &report.suggested_break_edges);
        assert!(verify_package_dag_acyclic(&repaired).is_acyclic);
    }

    #[test]
    fn test_package_dag_deep_chain_iterative_scale() {
        // 300-package deep dependency chain verifies iterative Tarjan avoids recursion overflow.
        let mut deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for i in 0..300usize {
            let pkg = format!("pkg_{i:04}");
            let mut set = BTreeSet::new();
            if i > 0 {
                set.insert(format!("pkg_{:04}", i - 1));
            }
            deps.insert(pkg, set);
        }

        let report = verify_package_dag_acyclic(&deps);
        assert!(report.is_acyclic);
        assert_eq!(report.total_packages, 300);
        assert_eq!(report.total_edges, 299);
        assert_eq!(
            report.topological_order.first().map(String::as_str),
            Some("pkg_0000")
        );
        assert_eq!(
            report.topological_order.last().map(String::as_str),
            Some("pkg_0299")
        );
    }

    #[test]
    fn test_mvs_diamond_dependency_selects_minimal_satisfying_version() {
        let mut reqs: BTreeMap<String, Vec<(String, SemVer)>> = BTreeMap::new();
        reqs.insert(
            "app".to_string(),
            vec![
                ("lib_a".to_string(), SemVer::new(1, 0, 0)),
                ("lib_b".to_string(), SemVer::new(1, 0, 0)),
            ],
        );
        reqs.insert(
            "lib_a".to_string(),
            vec![
                ("core_util".to_string(), SemVer::new(1, 2, 0)),
                ("crypto".to_string(), SemVer::new(2, 4, 1)),
            ],
        );
        reqs.insert(
            "lib_b".to_string(),
            vec![
                ("core_util".to_string(), SemVer::new(1, 5, 3)),
                ("crypto".to_string(), SemVer::new(2, 1, 9)),
            ],
        );

        let resolved = resolve_mvs_diamond_deps(&reqs)
            .expect("compatible diamond dependencies must resolve deterministically");

        assert_eq!(resolved.get("lib_a"), Some(&SemVer::new(1, 0, 0)));
        assert_eq!(resolved.get("lib_b"), Some(&SemVer::new(1, 0, 0)));
        assert_eq!(resolved.get("core_util"), Some(&SemVer::new(1, 5, 3)));
        assert_eq!(resolved.get("crypto"), Some(&SemVer::new(2, 4, 1)));
    }

    #[test]
    fn test_mvs_major_version_conflict_rejected() {
        let mut reqs: BTreeMap<String, Vec<(String, SemVer)>> = BTreeMap::new();
        reqs.insert(
            "service_a".to_string(),
            vec![
                ("http_client".to_string(), SemVer::new(1, 8, 0)),
                ("serde_wire".to_string(), SemVer::new(2, 0, 1)),
            ],
        );
        reqs.insert(
            "service_b".to_string(),
            vec![
                ("http_client".to_string(), SemVer::new(2, 0, 0)),
                ("serde_wire".to_string(), SemVer::new(3, 1, 0)),
            ],
        );

        let errs = resolve_mvs_diamond_deps(&reqs)
            .expect_err("incompatible major versions must fail with E-DEP-MAJOR-CONFLICT");
        assert_eq!(errs.len(), 2);
        assert!(errs[0].starts_with(DIAG_DEP_MAJOR_CONFLICT));
        assert!(errs[0].contains("http_client"));
        assert!(errs[1].starts_with(DIAG_DEP_MAJOR_CONFLICT));
        assert!(errs[1].contains("serde_wire"));
    }

    #[test]
    fn test_mvs_permutation_invariance_and_semver_parse() {
        let v = SemVer::parse("12.34.56").expect("valid SemVer must parse");
        assert_eq!(v, SemVer::new(12, 34, 56));
        assert_eq!(v.to_string(), "12.34.56");
        assert!(SemVer::parse("1.2").is_err());
        assert!(SemVer::parse("1.2.3.4").is_err());
        assert!(SemVer::parse("1.x.3").is_err());

        let mut reqs_a: BTreeMap<String, Vec<(String, SemVer)>> = BTreeMap::new();
        reqs_a.insert(
            "z_pkg".to_string(),
            vec![
                ("leaf".to_string(), SemVer::new(1, 3, 0)),
                ("leaf".to_string(), SemVer::new(1, 1, 0)),
            ],
        );
        reqs_a.insert(
            "a_pkg".to_string(),
            vec![("leaf".to_string(), SemVer::new(1, 3, 0))],
        );

        let mut reqs_b: BTreeMap<String, Vec<(String, SemVer)>> = BTreeMap::new();
        reqs_b.insert(
            "a_pkg".to_string(),
            vec![("leaf".to_string(), SemVer::new(1, 3, 0))],
        );
        reqs_b.insert(
            "z_pkg".to_string(),
            vec![
                ("leaf".to_string(), SemVer::new(1, 1, 0)),
                ("leaf".to_string(), SemVer::new(1, 3, 0)),
            ],
        );

        assert_eq!(
            resolve_mvs_diamond_deps(&reqs_a),
            resolve_mvs_diamond_deps(&reqs_b)
        );
    }
}
