//! Deterministic L0 Architecture Graph & Mermaid Projection (`src/diagram.rs`).
//! 100% pure deterministic projection from canonical `.gift` text SSOT.
//! Strictly uses `BTreeMap` and `BTreeSet` (zero `HashMap`/`HashSet`) to guarantee
//! bit-identical JSON and Mermaid output across runs and platforms.

use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use crate::{
    blame::ExternalMusConflict,
    surface::{ClauseKind, DesugaredSurface, OriginSpan},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphNodeKind {
    Design,
    State,
    RecordType,
    EnumType,
    Transition,
    ExternCapability,
    HardRedline,
    SoftPreference,
    UnresolvedHole,
    Effect,
    Authority,
    ExternalDependency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphEdgeKind {
    Owns,
    Transitions,
    RequiresEffect,
    RequiresAuthority,
    DependsOn,
    Constrains,
    HasHole,
    ConflictsInMus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub kind: GraphNodeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<OriginSpan>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: GraphEdgeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalmCoordinationClass {
    CoordinationFreeMonotonic,
    CoordinationRequiredNonMonotonic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalmSubjectKind {
    Transition,
    ExternCapability,
    HardRedline,
    SoftPreference,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalmEntry {
    pub subject_id: String,
    pub subject_kind: CalmSubjectKind,
    pub coordination_class: CalmCoordinationClass,
    pub effects: Vec<String>,
    pub authorities: Vec<String>,
    pub requires_explicit_authority: bool,
    pub has_explicit_authority: bool,
    pub authority_boundary_satisfied: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalmReport {
    pub entries: Vec<CalmEntry>,
    pub monotonic_count: usize,
    pub coordination_required_count: usize,
    pub unprotected_coordination_points: Vec<String>,
    pub all_coordination_points_authorized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchitectureGraph {
    pub schema: String,
    pub module_id: String,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub mermaid: String,
    pub calm_report: CalmReport,
}

fn sanitize_mermaid_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

fn escape_mermaid_label(raw: &str) -> String {
    raw.replace('"', "'")
}

pub fn render_mermaid(nodes: &[GraphNode], edges: &[GraphEdge]) -> String {
    let mut lines = Vec::new();
    lines.push("flowchart TD".to_owned());
    for node in nodes {
        let mid = sanitize_mermaid_id(&node.id);
        let lbl = escape_mermaid_label(&node.label);
        let decl = match node.kind {
            GraphNodeKind::Design => format!("  {mid}[\"design: {lbl}\"]"),
            GraphNodeKind::State => format!("  {mid}[(\"state: {lbl}\")]"),
            GraphNodeKind::RecordType => format!("  {mid}[\"record: {lbl}\"]"),
            GraphNodeKind::EnumType => format!("  {mid}[\"enum: {lbl}\"]"),
            GraphNodeKind::Transition => format!("  {mid}([\"transition: {lbl}\"])"),
            GraphNodeKind::ExternCapability => format!("  {mid}[[\"extern capability: {lbl}\"]]"),
            GraphNodeKind::HardRedline => format!("  {mid}{{{{\"redline: {lbl}\"}}}}"),
            GraphNodeKind::SoftPreference => format!("  {mid}(\"prefer: {lbl}\")"),
            GraphNodeKind::UnresolvedHole => format!("  {mid}{{\"?hole: {lbl}\"}}"),
            GraphNodeKind::Effect => format!("  {mid}>\"effect: {lbl}\"]"),
            GraphNodeKind::Authority => format!("  {mid}((\"authority: {lbl}\"))"),
            GraphNodeKind::ExternalDependency => format!("  {mid}[\"dep: {lbl}\"]"),
        };
        lines.push(decl);
    }
    for edge in edges {
        let from_id = sanitize_mermaid_id(&edge.from);
        let to_id = sanitize_mermaid_id(&edge.to);
        let edge_line = match (&edge.kind, &edge.label) {
            (GraphEdgeKind::ConflictsInMus, _) => format!("  {from_id} -.->|MUS_CONFLICT| {to_id}"),
            (_, Some(lbl)) => format!("  {from_id} -->|{}| {to_id}", escape_mermaid_label(lbl)),
            (kind, None) => format!("  {from_id} -->|{kind:?}| {to_id}"),
        };
        lines.push(edge_line);
    }
    lines.join("\n")
}

pub fn project_architecture_graph(
    desugared: &DesugaredSurface,
    external_mus: &[ExternalMusConflict],
) -> ArchitectureGraph {
    let mut node_map: BTreeMap<String, GraphNode> = BTreeMap::new();
    let mut edge_set: BTreeSet<GraphEdge> = BTreeSet::new();

    let mut add_node = |id: String, label: String, kind: GraphNodeKind, origin: Option<OriginSpan>| {
        node_map.entry(id.clone()).or_insert(GraphNode { id, label, kind, origin });
    };

    let facts = &desugared.architecture_facts;

    for r in &facts.records {
        add_node(
            format!("record:{r}"),
            r.clone(),
            GraphNodeKind::RecordType,
            desugared.origin_map.by_definition.get(r).cloned(),
        );
    }
    for e in &facts.enums {
        add_node(
            format!("enum:{e}"),
            e.clone(),
            GraphNodeKind::EnumType,
            desugared.origin_map.by_definition.get(e).cloned(),
        );
    }
    for d in &facts.designs {
        add_node(
            format!("design:{d}"),
            d.clone(),
            GraphNodeKind::Design,
            desugared.origin_map.by_clause_id.get(&format!("design:{d}")).cloned(),
        );
    }
    for (d, s) in &facts.states {
        let sid = format!("state:{s}");
        add_node(
            sid.clone(),
            s.clone(),
            GraphNodeKind::State,
            desugared.origin_map.by_definition.get(s).cloned(),
        );
        edge_set.insert(GraphEdge {
            from: format!("design:{d}"),
            to: sid,
            kind: GraphEdgeKind::Owns,
            label: Some("state".to_owned()),
        });
    }
    for (d, t) in &facts.transitions {
        let tid = format!("transition:{t}");
        add_node(
            tid.clone(),
            t.clone(),
            GraphNodeKind::Transition,
            desugared.origin_map.by_clause_id.get(&tid).cloned(),
        );
        edge_set.insert(GraphEdge {
            from: format!("design:{d}"),
            to: tid.clone(),
            kind: GraphEdgeKind::Transitions,
            label: Some("transition".to_owned()),
        });
        if let Some(effs) = desugared.obligations.effect_declarations.get(t) {
            for eff in effs {
                let eid = format!("effect:{eff}");
                add_node(eid.clone(), eff.clone(), GraphNodeKind::Effect, None);
                edge_set.insert(GraphEdge {
                    from: tid.clone(),
                    to: eid,
                    kind: GraphEdgeKind::RequiresEffect,
                    label: Some("effect".to_owned()),
                });
            }
        }
        if let Some(auths) = desugared.obligations.authority_requirements.get(t) {
            for auth in auths {
                let aid = format!("authority:{auth}");
                add_node(aid.clone(), auth.clone(), GraphNodeKind::Authority, None);
                edge_set.insert(GraphEdge {
                    from: tid.clone(),
                    to: aid,
                    kind: GraphEdgeKind::RequiresAuthority,
                    label: Some("authority".to_owned()),
                });
            }
        }
    }
    for (d, cap) in &facts.capabilities {
        let cid = format!("capability:{cap}");
        let cap_rec = desugared.obligations.extern_capabilities.iter().find(|c| &c.name == cap);
        add_node(
            cid.clone(),
            cap.clone(),
            GraphNodeKind::ExternCapability,
            cap_rec.map(|c| c.origin.clone()),
        );
        edge_set.insert(GraphEdge {
            from: format!("design:{d}"),
            to: cid.clone(),
            kind: GraphEdgeKind::Owns,
            label: Some("extern_capability".to_owned()),
        });
        if let Some(rec) = cap_rec {
            for eff in &rec.effects {
                let eid = format!("effect:{eff}");
                add_node(eid.clone(), eff.clone(), GraphNodeKind::Effect, None);
                edge_set.insert(GraphEdge {
                    from: cid.clone(),
                    to: eid,
                    kind: GraphEdgeKind::RequiresEffect,
                    label: Some("effect".to_owned()),
                });
            }
            for auth in &rec.authorities {
                let aid = format!("authority:{auth}");
                add_node(aid.clone(), auth.clone(), GraphNodeKind::Authority, None);
                edge_set.insert(GraphEdge {
                    from: cid.clone(),
                    to: aid,
                    kind: GraphEdgeKind::RequiresAuthority,
                    label: Some("authority".to_owned()),
                });
            }
            for la in &rec.linear_authorities {
                let aid = format!("authority:{la}");
                add_node(aid.clone(), la.clone(), GraphNodeKind::Authority, None);
                edge_set.insert(GraphEdge {
                    from: cid.clone(),
                    to: aid,
                    kind: GraphEdgeKind::RequiresAuthority,
                    label: Some("linear_authority".to_owned()),
                });
            }
        }
    }
    for ob in &desugared.obligations.obligations {
        let kind = if ob.kind == ClauseKind::Prefer {
            GraphNodeKind::SoftPreference
        } else {
            GraphNodeKind::HardRedline
        };
        add_node(
            ob.clause_id.clone(),
            ob.origin.clause_name.clone(),
            kind,
            Some(ob.origin.clone()),
        );
        if let Some(d) = facts.obligations_owner.get(&ob.clause_id) {
            edge_set.insert(GraphEdge {
                from: format!("design:{d}"),
                to: ob.clause_id.clone(),
                kind: GraphEdgeKind::Constrains,
                label: Some(if ob.hard { "hard_redline".to_owned() } else { "prefer".to_owned() }),
            });
        }
    }
    for hole in &desugared.obligations.holes {
        add_node(
            hole.clause_id.clone(),
            hole.name.clone(),
            GraphNodeKind::UnresolvedHole,
            Some(hole.origin.clone()),
        );
        if let Some(d) = facts.holes_owner.get(&hole.clause_id) {
            edge_set.insert(GraphEdge {
                from: format!("design:{d}"),
                to: hole.clause_id.clone(),
                kind: GraphEdgeKind::HasHole,
                label: Some("decide".to_owned()),
            });
        }
    }
    for (d, dep) in &facts.dependencies {
        let did = format!("dep:{dep}");
        add_node(did.clone(), dep.clone(), GraphNodeKind::ExternalDependency, None);
        edge_set.insert(GraphEdge {
            from: format!("design:{d}"),
            to: did,
            kind: GraphEdgeKind::DependsOn,
            label: Some("depends_on".to_owned()),
        });
    }
    for mus in external_mus {
        let mut sorted_ids: Vec<String> = mus.mus_clause_ids.clone();
        sorted_ids.sort();
        sorted_ids.dedup();
        for i in 0..sorted_ids.len() {
            for j in (i + 1)..sorted_ids.len() {
                edge_set.insert(GraphEdge {
                    from: sorted_ids[i].clone(),
                    to: sorted_ids[j].clone(),
                    kind: GraphEdgeKind::ConflictsInMus,
                    label: Some("mus_conflict".to_owned()),
                });
            }
        }
    }

    let nodes: Vec<GraphNode> = node_map.into_values().collect();
    let edges: Vec<GraphEdge> = edge_set.into_iter().collect();
    let mermaid = render_mermaid(&nodes, &edges);
    let calm_report = build_calm_report(desugared);

    ArchitectureGraph {
        schema: "gift.architecture-graph/1".to_owned(),
        module_id: desugared.module_id.clone(),
        nodes,
        edges,
        mermaid,
        calm_report,
    }
}

pub fn build_calm_report(desugared: &DesugaredSurface) -> CalmReport {
    let mut entry_map: BTreeMap<String, CalmEntry> = BTreeMap::new();
    let facts = &desugared.architecture_facts;

    for (_design, t) in &facts.transitions {
        let subject_id = format!("transition:{t}");
        let effects: Vec<String> = desugared
            .obligations
            .effect_declarations
            .get(t)
            .map(|v| v.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect())
            .unwrap_or_default();
        let authorities: Vec<String> = desugared
            .obligations
            .authority_requirements
            .get(t)
            .map(|v| v.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect())
            .unwrap_or_default();
        let coordination_class = if effects.is_empty() {
            CalmCoordinationClass::CoordinationFreeMonotonic
        } else {
            CalmCoordinationClass::CoordinationRequiredNonMonotonic
        };
        let requires_explicit_authority =
            coordination_class == CalmCoordinationClass::CoordinationRequiredNonMonotonic;
        let has_explicit_authority = !authorities.is_empty();
        entry_map.insert(
            subject_id.clone(),
            CalmEntry {
                subject_id,
                subject_kind: CalmSubjectKind::Transition,
                coordination_class,
                effects,
                authorities,
                requires_explicit_authority,
                has_explicit_authority,
                authority_boundary_satisfied: !requires_explicit_authority || has_explicit_authority,
            },
        );
    }

    for (_design, cap) in &facts.capabilities {
        let subject_id = format!("capability:{cap}");
        let cap_rec = desugared.obligations.extern_capabilities.iter().find(|c| &c.name == cap);
        let effects: Vec<String> = cap_rec
            .map(|r| r.effects.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect())
            .unwrap_or_default();
        let authorities: Vec<String> = cap_rec
            .map(|r| {
                r.authorities
                    .iter()
                    .chain(r.linear_authorities.iter())
                    .cloned()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect()
            })
            .unwrap_or_default();
        let coordination_class = if effects.is_empty() {
            CalmCoordinationClass::CoordinationFreeMonotonic
        } else {
            CalmCoordinationClass::CoordinationRequiredNonMonotonic
        };
        let requires_explicit_authority =
            coordination_class == CalmCoordinationClass::CoordinationRequiredNonMonotonic;
        let has_explicit_authority = !authorities.is_empty();
        entry_map.insert(
            subject_id.clone(),
            CalmEntry {
                subject_id,
                subject_kind: CalmSubjectKind::ExternCapability,
                coordination_class,
                effects,
                authorities,
                requires_explicit_authority,
                has_explicit_authority,
                authority_boundary_satisfied: !requires_explicit_authority || has_explicit_authority,
            },
        );
    }

    for ob in &desugared.obligations.obligations {
        let subject_kind = if ob.kind == ClauseKind::Prefer {
            CalmSubjectKind::SoftPreference
        } else {
            CalmSubjectKind::HardRedline
        };
        entry_map.insert(
            ob.clause_id.clone(),
            CalmEntry {
                subject_id: ob.clause_id.clone(),
                subject_kind,
                coordination_class: CalmCoordinationClass::CoordinationFreeMonotonic,
                effects: Vec::new(),
                authorities: Vec::new(),
                requires_explicit_authority: false,
                has_explicit_authority: false,
                authority_boundary_satisfied: true,
            },
        );
    }

    let entries: Vec<CalmEntry> = entry_map.into_values().collect();
    let monotonic_count = entries
        .iter()
        .filter(|e| e.coordination_class == CalmCoordinationClass::CoordinationFreeMonotonic)
        .count();
    let coordination_required_count = entries.len() - monotonic_count;
    let unprotected_coordination_points: Vec<String> = entries
        .iter()
        .filter(|e| !e.authority_boundary_satisfied)
        .map(|e| e.subject_id.clone())
        .collect();
    let all_coordination_points_authorized = unprotected_coordination_points.is_empty();

    CalmReport {
        entries,
        monotonic_count,
        coordination_required_count,
        unprotected_coordination_points,
        all_coordination_points_authorized,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorityChangeKind {
    AddedSubject,
    RemovedSubject,
    Expanded,
    Restricted,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorityBoundaryChange {
    pub subject_id: String,
    pub change_kind: AuthorityChangeKind,
    pub added_authorities: Vec<String>,
    pub removed_authorities: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedlineChangeKind {
    Added,
    Removed,
    SeverityChanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedlineChange {
    pub clause_id: String,
    pub label: String,
    pub change_kind: RedlineChangeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_kind: Option<GraphNodeKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_kind: Option<GraphNodeKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalmChangeKind {
    Added,
    Removed,
    ClassificationChanged,
    AuthorizationStatusChanged,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalmDiffEntry {
    pub subject_id: String,
    pub change_kind: CalmChangeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_class: Option<CalmCoordinationClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_class: Option<CalmCoordinationClass>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_authorized: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_authorized: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalmDiffSummary {
    pub before_monotonic_count: usize,
    pub after_monotonic_count: usize,
    pub before_coordination_required_count: usize,
    pub after_coordination_required_count: usize,
    pub added_unprotected_points: Vec<String>,
    pub resolved_unprotected_points: Vec<String>,
    pub entry_changes: Vec<CalmDiffEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchitectureGraphDiff {
    pub schema: String,
    pub before_module_id: String,
    pub after_module_id: String,
    pub added_nodes: Vec<GraphNode>,
    pub removed_nodes: Vec<GraphNode>,
    pub added_edges: Vec<GraphEdge>,
    pub removed_edges: Vec<GraphEdge>,
    pub authority_boundary_changes: Vec<AuthorityBoundaryChange>,
    pub redline_changes: Vec<RedlineChange>,
    pub calm_changes: CalmDiffSummary,
}

impl ArchitectureGraphDiff {
    pub fn is_empty(&self) -> bool {
        self.added_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.added_edges.is_empty()
            && self.removed_edges.is_empty()
            && self.authority_boundary_changes.is_empty()
            && self.redline_changes.is_empty()
            && self.calm_changes.entry_changes.is_empty()
            && self.calm_changes.added_unprotected_points.is_empty()
            && self.calm_changes.resolved_unprotected_points.is_empty()
    }
}

pub fn diff_architecture_graphs(
    before: &ArchitectureGraph,
    after: &ArchitectureGraph,
) -> ArchitectureGraphDiff {
    let before_nodes: BTreeMap<&str, &GraphNode> =
        before.nodes.iter().map(|n| (n.id.as_str(), n)).collect();
    let after_nodes: BTreeMap<&str, &GraphNode> =
        after.nodes.iter().map(|n| (n.id.as_str(), n)).collect();

    let added_nodes: Vec<GraphNode> = after_nodes
        .iter()
        .filter(|(id, _)| !before_nodes.contains_key(*id))
        .map(|(_, node)| (*node).clone())
        .collect();
    let removed_nodes: Vec<GraphNode> = before_nodes
        .iter()
        .filter(|(id, _)| !after_nodes.contains_key(*id))
        .map(|(_, node)| (*node).clone())
        .collect();

    let before_edges: BTreeSet<GraphEdge> = before.edges.iter().cloned().collect();
    let after_edges: BTreeSet<GraphEdge> = after.edges.iter().cloned().collect();
    let added_edges: Vec<GraphEdge> = after_edges.difference(&before_edges).cloned().collect();
    let removed_edges: Vec<GraphEdge> = before_edges.difference(&after_edges).cloned().collect();

    let collect_authorities = |graph: &ArchitectureGraph| -> BTreeMap<String, BTreeSet<String>> {
        let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for edge in &graph.edges {
            if edge.kind == GraphEdgeKind::RequiresAuthority {
                map.entry(edge.from.clone()).or_default().insert(edge.to.clone());
            }
        }
        map
    };
    let before_auths = collect_authorities(before);
    let after_auths = collect_authorities(after);
    let all_auth_subjects: BTreeSet<&str> = before_auths
        .keys()
        .chain(after_auths.keys())
        .map(String::as_str)
        .collect();

    let mut authority_boundary_changes = Vec::new();
    for subject in all_auth_subjects {
        let empty = BTreeSet::new();
        let b_set = before_auths.get(subject).unwrap_or(&empty);
        let a_set = after_auths.get(subject).unwrap_or(&empty);
        if b_set == a_set { continue; }
        let added_authorities: Vec<String> = a_set.difference(b_set).cloned().collect();
        let removed_authorities: Vec<String> = b_set.difference(a_set).cloned().collect();
        let change_kind = match (before_nodes.contains_key(subject), after_nodes.contains_key(subject)) {
            (false, true) => AuthorityChangeKind::AddedSubject,
            (true, false) => AuthorityChangeKind::RemovedSubject,
            _ => match (!added_authorities.is_empty(), !removed_authorities.is_empty()) {
                (true, false) => AuthorityChangeKind::Expanded,
                (false, true) => AuthorityChangeKind::Restricted,
                _ => AuthorityChangeKind::Modified,
            },
        };
        authority_boundary_changes.push(AuthorityBoundaryChange {
            subject_id: subject.to_owned(),
            change_kind,
            added_authorities,
            removed_authorities,
        });
    }

    let is_redline = |k: GraphNodeKind| matches!(k, GraphNodeKind::HardRedline | GraphNodeKind::SoftPreference);
    let before_redlines: BTreeMap<&str, &GraphNode> = before.nodes.iter().filter(|n| is_redline(n.kind)).map(|n| (n.id.as_str(), n)).collect();
    let after_redlines: BTreeMap<&str, &GraphNode> = after.nodes.iter().filter(|n| is_redline(n.kind)).map(|n| (n.id.as_str(), n)).collect();
    let all_redline_ids: BTreeSet<&str> = before_redlines.keys().chain(after_redlines.keys()).copied().collect();

    let mut redline_changes = Vec::new();
    for cid in all_redline_ids {
        match (before_redlines.get(cid), after_redlines.get(cid)) {
            (None, Some(after_node)) => redline_changes.push(RedlineChange {
                clause_id: cid.to_owned(),
                label: after_node.label.clone(),
                change_kind: RedlineChangeKind::Added,
                before_kind: None,
                after_kind: Some(after_node.kind),
            }),
            (Some(before_node), None) => redline_changes.push(RedlineChange {
                clause_id: cid.to_owned(),
                label: before_node.label.clone(),
                change_kind: RedlineChangeKind::Removed,
                before_kind: Some(before_node.kind),
                after_kind: None,
            }),
            (Some(before_node), Some(after_node)) if before_node.kind != after_node.kind => {
                redline_changes.push(RedlineChange {
                    clause_id: cid.to_owned(),
                    label: after_node.label.clone(),
                    change_kind: RedlineChangeKind::SeverityChanged,
                    before_kind: Some(before_node.kind),
                    after_kind: Some(after_node.kind),
                });
            }
            _ => {}
        }
    }

    let before_calm: BTreeMap<&str, &CalmEntry> = before
        .calm_report
        .entries
        .iter()
        .map(|e| (e.subject_id.as_str(), e))
        .collect();
    let after_calm: BTreeMap<&str, &CalmEntry> = after
        .calm_report
        .entries
        .iter()
        .map(|e| (e.subject_id.as_str(), e))
        .collect();
    let all_calm_ids: BTreeSet<&str> = before_calm
        .keys()
        .chain(after_calm.keys())
        .copied()
        .collect();
    let mut entry_changes = Vec::new();
    for sid in all_calm_ids {
        match (before_calm.get(sid), after_calm.get(sid)) {
            (None, Some(after_e)) => entry_changes.push(CalmDiffEntry {
                subject_id: sid.to_owned(),
                change_kind: CalmChangeKind::Added,
                before_class: None,
                after_class: Some(after_e.coordination_class),
                before_authorized: None,
                after_authorized: Some(after_e.authority_boundary_satisfied),
            }),
            (Some(before_e), None) => entry_changes.push(CalmDiffEntry {
                subject_id: sid.to_owned(),
                change_kind: CalmChangeKind::Removed,
                before_class: Some(before_e.coordination_class),
                after_class: None,
                before_authorized: Some(before_e.authority_boundary_satisfied),
                after_authorized: None,
            }),
            (Some(before_e), Some(after_e)) => {
                if before_e.coordination_class != after_e.coordination_class {
                    entry_changes.push(CalmDiffEntry {
                        subject_id: sid.to_owned(),
                        change_kind: CalmChangeKind::ClassificationChanged,
                        before_class: Some(before_e.coordination_class),
                        after_class: Some(after_e.coordination_class),
                        before_authorized: Some(before_e.authority_boundary_satisfied),
                        after_authorized: Some(after_e.authority_boundary_satisfied),
                    });
                } else if before_e.authority_boundary_satisfied != after_e.authority_boundary_satisfied {
                    entry_changes.push(CalmDiffEntry {
                        subject_id: sid.to_owned(),
                        change_kind: CalmChangeKind::AuthorizationStatusChanged,
                        before_class: Some(before_e.coordination_class),
                        after_class: Some(after_e.coordination_class),
                        before_authorized: Some(before_e.authority_boundary_satisfied),
                        after_authorized: Some(after_e.authority_boundary_satisfied),
                    });
                }
            }
            (None, None) => {}
        }
    }
    let before_unprot: BTreeSet<String> = before
        .calm_report
        .unprotected_coordination_points
        .iter()
        .cloned()
        .collect();
    let after_unprot: BTreeSet<String> = after
        .calm_report
        .unprotected_coordination_points
        .iter()
        .cloned()
        .collect();
    let added_unprotected_points: Vec<String> =
        after_unprot.difference(&before_unprot).cloned().collect();
    let resolved_unprotected_points: Vec<String> =
        before_unprot.difference(&after_unprot).cloned().collect();
    let calm_changes = CalmDiffSummary {
        before_monotonic_count: before.calm_report.monotonic_count,
        after_monotonic_count: after.calm_report.monotonic_count,
        before_coordination_required_count: before.calm_report.coordination_required_count,
        after_coordination_required_count: after.calm_report.coordination_required_count,
        added_unprotected_points,
        resolved_unprotected_points,
        entry_changes,
    };

    ArchitectureGraphDiff {
        schema: "gift.architecture-graph-diff/1".to_owned(),
        before_module_id: before.module_id.clone(),
        after_module_id: after.module_id.clone(),
        added_nodes,
        removed_nodes,
        added_edges,
        removed_edges,
        authority_boundary_changes,
        redline_changes,
        calm_changes,
    }
}
