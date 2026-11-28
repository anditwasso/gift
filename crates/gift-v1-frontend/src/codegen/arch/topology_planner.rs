//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Crate Topology Planner & `O(V + E)` Tarjan SCC / Zone-Boundary Graph Analyzer
//! for Gift P-1 Rust-0 Emission.
//!
//! Decides whether a Gift module graph emits as a standalone `#![no_std]`-first
//! single crate (`SingleCrate`) or upgrades to a 3-zone hexagonal Cargo
//! workspace (`ThreeZoneHexagonalWorkspace`) by:
//! 1. Running iterative `O(V + E)` Tarjan Strongly Connected Components
//!    ([`tarjan_scc_modules`]) over module dependency edges;
//! 2. Verifying the condensation DAG is strictly acyclic with zero illegal
//!    cross-zone cycles or upward zone dependencies (`ZoneA -> ZoneB/C`, `ZoneB -> ZoneC`);
//! 3. Deriving the minimal 3-Zone cut directly from the verified module graph
//!    ([`plan_topology_from_module_graph`]).

use crate::rust0_crate_emitter::{CrateEmitConfig, EmittedRustCrate, emit_publishable_rust0_crate};
use crate::workspace_manifest::Rust0ArchitectureLimits;
use std::collections::{BTreeMap, BTreeSet};

const ERR_E_TOPO_CONDENSATION_CYCLE: &str = "E-TOPO-CONDENSATION-CYCLE";
const ERR_E_TOPO_CROSS_ZONE_CYCLE: &str = "E-TOPO-CROSS-ZONE-CYCLE";
const ERR_E_TOPO_DUP_MODULE: &str = "E-TOPO-DUP-MODULE";
const ERR_E_TOPO_EMPTY_MODULE: &str = "E-TOPO-EMPTY-MODULE";
const ERR_E_TOPO_ILLEGAL_ZONE_DEP: &str = "E-TOPO-ILLEGAL-ZONE-DEP";
const ERR_E_TOPO_UNKNOWN_MODULE: &str = "E-TOPO-UNKNOWN-MODULE";

/// Architectural zone classification for a module vertex in the dependency graph.
///
/// Ordered strictly `ZoneA < ZoneB < ZoneC`. Valid dependencies flow downward only
/// (`ZoneC -> ZoneB -> ZoneA`); any upward edge (`ZoneA -> ZoneB/C` or `ZoneB -> ZoneC`)
/// violates `#![no_std]` Zone A isolation and is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModuleZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

/// Module vertex descriptor for graph-driven Rust-0 topology planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleZoneNode {
    pub module_name: String,
    pub zone: ModuleZone,
    pub has_io_ports: bool,
}

/// Input descriptor for planning Rust-0 crate vs workspace topology.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateTopologyInput {
    pub package_name: String,
    pub has_io_ports: bool,
    pub has_zone_c_adapters: bool,
    pub has_zone_b_workflows: bool,
    pub rust0_core_body: String,
}

/// Planned Cargo topology kind for emitted Rust-0 artifacts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedTopologyKind {
    /// Standalone single Rust 2024 crate (pure Zone A default).
    SingleCrate,
    /// Three-zone hexagonal Cargo workspace (`core` / `workflows` / `adapters`).
    ThreeZoneHexagonalWorkspace,
}

/// Deterministic topology decision emitted by [`plan_rust0_crate_topology`] and
/// [`plan_topology_from_module_graph`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopologyPlan {
    pub kind: PlannedTopologyKind,
    pub reason: String,
    pub enforces_no_std_core: bool,
}

/// Computes Strongly Connected Components (SCCs) of a directed module dependency
/// graph using iterative `O(V + E)` Tarjan's algorithm.
///
/// Vertices are indexed in deterministic lexicographic order (`BTreeSet`/`BTreeMap`).
/// Each returned component is sorted lexicographically, and components are emitted in
/// reverse topological order of the condensation DAG (sinks first).
#[must_use]
pub fn tarjan_scc_modules(edges: &BTreeMap<String, Vec<String>>) -> Vec<Vec<String>> {
    let mut vertex_set: BTreeSet<&str> = BTreeSet::new();
    for (src, targets) in edges {
        vertex_set.insert(src.as_str());
        for dst in targets {
            vertex_set.insert(dst.as_str());
        }
    }

    let id_to_name: Vec<String> = vertex_set.into_iter().map(String::from).collect();
    let n = id_to_name.len();
    if n == 0 {
        return Vec::new();
    }

    let mut name_to_id: BTreeMap<&str, usize> = BTreeMap::new();
    for (idx, name) in id_to_name.iter().enumerate() {
        name_to_id.insert(name.as_str(), idx);
    }

    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (src, targets) in edges {
        if let Some(&u) = name_to_id.get(src.as_str()) {
            for dst in targets {
                if let Some(&v) = name_to_id.get(dst.as_str()) {
                    adj[u].push(v);
                }
            }
        }
    }

    let mut index: Vec<Option<usize>> = vec![None; n];
    let mut lowlink: Vec<usize> = vec![0; n];
    let mut on_stack: Vec<bool> = vec![false; n];
    let mut tarjan_stack: Vec<usize> = Vec::with_capacity(n);
    let mut call_stack: Vec<(usize, usize)> = Vec::with_capacity(n);
    let mut next_index: usize = 0;
    let mut sccs: Vec<Vec<String>> = Vec::new();

    for start in 0..n {
        if index[start].is_some() {
            continue;
        }
        index[start] = Some(next_index);
        lowlink[start] = next_index;
        next_index += 1;
        tarjan_stack.push(start);
        on_stack[start] = true;
        call_stack.push((start, 0));

        while let Some((v_ref, edge_pos)) = call_stack.last_mut() {
            let v = *v_ref;
            if *edge_pos < adj[v].len() {
                let w = adj[v][*edge_pos];
                *edge_pos += 1;
                if index[w].is_none() {
                    index[w] = Some(next_index);
                    lowlink[w] = next_index;
                    next_index += 1;
                    tarjan_stack.push(w);
                    on_stack[w] = true;
                    call_stack.push((w, 0));
                } else if on_stack[w]
                    && let Some(w_idx) = index[w]
                    && w_idx < lowlink[v]
                {
                    lowlink[v] = w_idx;
                }
            } else {
                call_stack.pop();
                if let Some(&(parent, _)) = call_stack.last()
                    && lowlink[v] < lowlink[parent]
                {
                    lowlink[parent] = lowlink[v];
                }
                if index[v] == Some(lowlink[v]) {
                    let mut component: Vec<String> = Vec::new();
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        if let Some(name) = id_to_name.get(w) {
                            component.push(name.clone());
                        }
                        if w == v {
                            break;
                        }
                    }
                    component.sort();
                    sccs.push(component);
                }
            }
        }
    }

    sccs
}

/// Analyzes a module dependency graph with `O(V + E)` Tarjan SCCs, verifies that
/// the condensation DAG is strictly acyclic with zero cross-zone cycles or upward
/// zone dependencies (`ZoneA -> ZoneB/C`, `ZoneB -> ZoneC`), and derives the
/// minimal 3-Zone cut (`SingleCrate` vs `ThreeZoneHexagonalWorkspace`).
///
/// # Errors
/// Returns a structured `E-TOPO-*` diagnostic if:
/// - Duplicate or undeclared module names appear in `nodes`/`edges`;
/// - Any strongly connected component spans multiple zones (`E-TOPO-CROSS-ZONE-CYCLE`);
/// - Any directed dependency points upward from a lower zone to a higher zone
///   (`E-TOPO-ILLEGAL-ZONE-DEP`), such as Zone A depending on Zone B or Zone C.
pub fn plan_topology_from_module_graph(
    nodes: &[ModuleZoneNode],
    edges: &[(String, String)],
    limits: &Rust0ArchitectureLimits,
) -> Result<TopologyPlan, String> {
    let mut node_map: BTreeMap<&str, &ModuleZoneNode> = BTreeMap::new();
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for node in nodes {
        let name = node.module_name.trim();
        if name.is_empty() {
            return Err(format!(
                "{}: module_name must not be empty",
                ERR_E_TOPO_EMPTY_MODULE,
            ));
        }
        if node_map.insert(name, node).is_some() {
            return Err(format!(
                "{}: duplicate module `{name}` in dependency graph",
                ERR_E_TOPO_DUP_MODULE
            ));
        }
        adj.entry(name.to_owned()).or_default();
    }

    for (src, dst) in edges {
        let src_name = src.trim();
        let dst_name = dst.trim();
        if !node_map.contains_key(src_name) {
            return Err(format!(
                "{}: edge source `{src_name}` is not declared in nodes",
                ERR_E_TOPO_UNKNOWN_MODULE
            ));
        }
        if !node_map.contains_key(dst_name) {
            return Err(format!(
                "{}: edge target `{dst_name}` is not declared in nodes",
                ERR_E_TOPO_UNKNOWN_MODULE
            ));
        }
        adj.entry(src_name.to_owned())
            .or_default()
            .push(dst_name.to_owned());
    }

    // 1. Run O(V + E) Tarjan SCC decomposition.
    let sccs = tarjan_scc_modules(&adj);
    let mut scc_of: BTreeMap<&str, usize> = BTreeMap::new();

    for (scc_id, comp) in sccs.iter().enumerate() {
        let mut comp_zones: BTreeSet<ModuleZone> = BTreeSet::new();
        for mod_name in comp {
            scc_of.insert(mod_name.as_str(), scc_id);
            if let Some(node) = node_map.get(mod_name.as_str()) {
                comp_zones.insert(node.zone);
            }
        }
        if comp.len() > 1 && comp_zones.len() > 1 {
            return Err(format!(
                "{}: illegal cross-zone dependency cycle across modules [{}]",
                ERR_E_TOPO_CROSS_ZONE_CYCLE,
                comp.join(", ")
            ));
        }
    }

    // 2. Verify condensation DAG acyclicity and downward-only zone edges,
    //    counting minimal cross-zone cut edges (ZoneC -> ZoneB/A, ZoneB -> ZoneA).
    let mut cross_zone_cut_edges: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (src, dst) in edges {
        let src_name = src.trim();
        let dst_name = dst.trim();
        let Some(src_node) = node_map.get(src_name) else {
            continue;
        };
        let Some(dst_node) = node_map.get(dst_name) else {
            continue;
        };

        if src_node.zone < dst_node.zone {
            return Err(format!(
                "{}: `{src_name}` ({:?}) must not depend on `{dst_name}` ({:?})",
                ERR_E_TOPO_ILLEGAL_ZONE_DEP,
                src_node.zone, dst_node.zone
            ));
        }

        if let (Some(&src_scc), Some(&dst_scc)) = (scc_of.get(src_name), scc_of.get(dst_name))
            && src_scc != dst_scc
            && src_scc < dst_scc
        {
            return Err(format!(
                "{}: non-acyclic condensation edge `{src_name}` -> `{dst_name}`",
                ERR_E_TOPO_CONDENSATION_CYCLE
            ));
        }

        if src_node.zone > dst_node.zone {
            cross_zone_cut_edges.insert((src_name, dst_name));
        }
    }

    // 3. Derive minimal 3-Zone cut metrics from verified module graph.
    let mut zone_a_count: usize = 0;
    let mut zone_b_count: usize = 0;
    let mut zone_c_count: usize = 0;
    let mut has_io_ports = false;

    for node in nodes {
        if node.has_io_ports {
            has_io_ports = true;
        }
        match node.zone {
            ModuleZone::ZoneA => zone_a_count += 1,
            ModuleZone::ZoneB => zone_b_count += 1,
            ModuleZone::ZoneC => zone_c_count += 1,
        }
    }

    let has_boundary_layers = has_io_ports || zone_b_count > 0 || zone_c_count > 0;
    if !has_boundary_layers {
        return Ok(TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: format!(
                "graph-verified pure Zone A DAG ({zone_a_count} modules, {} SCCs, 0 cross-zone cut edges)",
                sccs.len()
            ),
            enforces_no_std_core: true,
        });
    }

    if limits.auto_upgrade_workspace_on_io_ports {
        Ok(TopologyPlan {
            kind: PlannedTopologyKind::ThreeZoneHexagonalWorkspace,
            reason: format!(
                "graph-verified 3-zone minimal cut (ZoneA={zone_a_count}, ZoneB={zone_b_count}, ZoneC={zone_c_count}, {} SCCs, {} cut edges)",
                sccs.len(),
                cross_zone_cut_edges.len()
            ),
            enforces_no_std_core: true,
        })
    } else {
        Ok(TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: format!(
                "retained single crate despite graph-verified boundary cut (ZoneA={zone_a_count}, ZoneB={zone_b_count}, ZoneC={zone_c_count}, {} cut edges) because auto_upgrade_workspace_on_io_ports is disabled",
                cross_zone_cut_edges.len()
            ),
            enforces_no_std_core: true,
        })
    }
}

/// Plans whether the given Gift module should emit as a `SingleCrate` or upgrade
/// to a `ThreeZoneHexagonalWorkspace`.
///
/// Pure Zone A modules (no IO ports, no Zone B workflows, no Zone C adapters)
/// always stay `SingleCrate`. When any boundary layer is present and
/// `limits.auto_upgrade_workspace_on_io_ports` is `true`, upgrades to
/// `ThreeZoneHexagonalWorkspace` while keeping `enforces_no_std_core = true`.
#[must_use]
pub fn plan_rust0_crate_topology(
    input: &CrateTopologyInput,
    limits: &Rust0ArchitectureLimits,
) -> TopologyPlan {
    let mut triggers: Vec<&'static str> = Vec::new();
    if input.has_io_ports {
        triggers.push("io_ports");
    }
    if input.has_zone_b_workflows {
        triggers.push("zone_b_workflows");
    }
    if input.has_zone_c_adapters {
        triggers.push("zone_c_adapters");
    }

    if triggers.is_empty() {
        return TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: String::from(
                "pure Zone A core with no IO ports, Zone B workflows, or Zone C adapters",
            ),
            enforces_no_std_core: true,
        };
    }

    let trigger_list = triggers.join(", ");
    if limits.auto_upgrade_workspace_on_io_ports {
        TopologyPlan {
            kind: PlannedTopologyKind::ThreeZoneHexagonalWorkspace,
            reason: format!(
                "upgraded to 3-zone hexagonal workspace due to boundary layers: {trigger_list}"
            ),
            enforces_no_std_core: true,
        }
    } else {
        TopologyPlan {
            kind: PlannedTopologyKind::SingleCrate,
            reason: format!(
                "retained single crate despite boundary layers ({trigger_list}) because auto_upgrade_workspace_on_io_ports is disabled"
            ),
            enforces_no_std_core: true,
        }
    }
}

/// Emits a standalone publishable Rust 2024 `#![no_std]`-default crate from a
/// [`CrateTopologyInput`] via [`emit_publishable_rust0_crate`].
///
/// # Errors
/// Propagates validation errors from [`emit_publishable_rust0_crate`] when
/// `package_name` or `rust0_core_body` violates Cargo/Rust-0 rules.
pub fn emit_single_crate_from_plan(input: &CrateTopologyInput) -> Result<EmittedRustCrate, String> {
    let mut config = CrateEmitConfig::new(input.package_name.clone());
    config.no_std_default = true;
    emit_publishable_rust0_crate(&config, &input.rust0_core_body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tarjan_scc_detects_cycles_and_condensation_order() {
        let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        edges.insert("a".to_string(), vec!["b".to_string()]);
        edges.insert("b".to_string(), vec!["c".to_string(), "d".to_string()]);
        edges.insert("c".to_string(), vec!["a".to_string()]);
        edges.insert("d".to_string(), Vec::new());

        let sccs = tarjan_scc_modules(&edges);
        assert_eq!(sccs.len(), 2);
        assert_eq!(sccs[0], vec!["d".to_string()]);
        assert_eq!(
            sccs[1],
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
    }

    #[test]
    fn plan_topology_from_module_graph_derives_single_crate_for_pure_zone_a() {
        let nodes = vec![
            ModuleZoneNode {
                module_name: "types".to_string(),
                zone: ModuleZone::ZoneA,
                has_io_ports: false,
            },
            ModuleZoneNode {
                module_name: "logic".to_string(),
                zone: ModuleZone::ZoneA,
                has_io_ports: false,
            },
        ];
        let edges = vec![("logic".to_string(), "types".to_string())];
        let limits = Rust0ArchitectureLimits {
            auto_upgrade_workspace_on_io_ports: true,
            ..Rust0ArchitectureLimits::default()
        };

        let plan = plan_topology_from_module_graph(&nodes, &edges, &limits)
            .expect("pure Zone A DAG must succeed");
        assert_eq!(plan.kind, PlannedTopologyKind::SingleCrate);
        assert!(plan.enforces_no_std_core);
        assert!(plan.reason.contains("0 cross-zone cut edges"));
    }

    #[test]
    fn plan_topology_from_module_graph_derives_three_zone_cut_from_dag() {
        let nodes = vec![
            ModuleZoneNode {
                module_name: "core_ledger".to_string(),
                zone: ModuleZone::ZoneA,
                has_io_ports: false,
            },
            ModuleZoneNode {
                module_name: "workflow_transfer".to_string(),
                zone: ModuleZone::ZoneB,
                has_io_ports: true,
            },
            ModuleZoneNode {
                module_name: "host_pg_adapter".to_string(),
                zone: ModuleZone::ZoneC,
                has_io_ports: false,
            },
        ];
        let edges = vec![
            ("workflow_transfer".to_string(), "core_ledger".to_string()),
            (
                "host_pg_adapter".to_string(),
                "workflow_transfer".to_string(),
            ),
            ("host_pg_adapter".to_string(), "core_ledger".to_string()),
        ];
        let mut limits = Rust0ArchitectureLimits {
            auto_upgrade_workspace_on_io_ports: true,
            ..Rust0ArchitectureLimits::default()
        };

        let plan = plan_topology_from_module_graph(&nodes, &edges, &limits)
            .expect("valid 3-zone DAG must succeed");
        assert_eq!(plan.kind, PlannedTopologyKind::ThreeZoneHexagonalWorkspace);
        assert!(plan.enforces_no_std_core);
        assert!(plan.reason.contains("3 cut edges"));

        limits.auto_upgrade_workspace_on_io_ports = false;
        let retained = plan_topology_from_module_graph(&nodes, &edges, &limits)
            .expect("disabled auto-upgrade must still succeed");
        assert_eq!(retained.kind, PlannedTopologyKind::SingleCrate);
    }

    #[test]
    fn plan_topology_from_module_graph_rejects_cross_zone_cycle_and_upward_edge() {
        let nodes = vec![
            ModuleZoneNode {
                module_name: "domain".to_string(),
                zone: ModuleZone::ZoneA,
                has_io_ports: false,
            },
            ModuleZoneNode {
                module_name: "workflow".to_string(),
                zone: ModuleZone::ZoneB,
                has_io_ports: true,
            },
            ModuleZoneNode {
                module_name: "adapter".to_string(),
                zone: ModuleZone::ZoneC,
                has_io_ports: false,
            },
        ];
        let limits = Rust0ArchitectureLimits::default();

        let cycle_edges = vec![
            ("domain".to_string(), "workflow".to_string()),
            ("workflow".to_string(), "domain".to_string()),
        ];
        let cycle_err = plan_topology_from_module_graph(&nodes, &cycle_edges, &limits)
            .expect_err("cross-zone cycle must be rejected");
        assert!(cycle_err.contains(ERR_E_TOPO_CROSS_ZONE_CYCLE));

        let upward_edges = vec![("domain".to_string(), "adapter".to_string())];
        let upward_err = plan_topology_from_module_graph(&nodes, &upward_edges, &limits)
            .expect_err("Zone A -> Zone C dependency must be rejected");
        assert!(upward_err.contains(ERR_E_TOPO_ILLEGAL_ZONE_DEP));
    }
}
