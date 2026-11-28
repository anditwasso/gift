// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

use super::{
    compute_domain_blake3, PkgError, SemVer, VersionReq, BUDGET_DIGEST_DOMAIN, ERR_PKG_CONFLICT,
    ERR_PKG_DIAMOND_ISOLATION, GFI1_DIGEST_DOMAIN, TREE_DIGEST_DOMAIN,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

struct BestUndecided<'a> {
    candidate_count: usize,
    slot: &'a SlotKey,
    combined_req: VersionReq,
    candidates: Vec<SemVer>,
    blocking_clause_ids: BTreeSet<usize>,
}

// ============================================================================
// 2. `PubGrubResolver`: deterministic dependency resolution with conflict-clause backtracking and diamond isolation.
// ============================================================================

/// Version selection strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionStrategy {
    /// Selects the highest compatible version satisfying constraints (deterministic descending order).
    HighestCompatible,
    /// Minimal Version Selection (MVS, deterministic ascending order).
    MinimalVersionSelection,
}

/// Dependency resolution and diamond-isolation policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolutionPolicy {
    pub strategy: SelectionStrategy,
    /// Explicit allowlist of package names permitted to coexist across major versions (empty by default: strict single-version).
    pub allow_major_split: BTreeSet<String>,
}

impl Default for ResolutionPolicy {
    fn default() -> Self {
        Self {
            strategy: SelectionStrategy::HighestCompatible,
            allow_major_split: BTreeSet::new(),
        }
    }
}

/// Manifest for a single package version in the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageManifest {
    pub name: String,
    pub version: SemVer,
    pub dependencies: BTreeMap<String, VersionReq>,
    pub source_tree_blake3: String,
    pub gfi1_iface_blake3: String,
    pub effect_budget_blake3: String,
}

impl PackageManifest {
    /// Convenience constructor generating deterministic default digests from package name and version (overridable for tests or offline workflows).
    pub fn new(
        name: impl Into<String>,
        version: SemVer,
        dependencies: BTreeMap<String, VersionReq>,
    ) -> Self {
        let name = name.into();
        let seed = format!("{name}@{version}");
        Self {
            source_tree_blake3: compute_domain_blake3(TREE_DIGEST_DOMAIN, seed.as_bytes()),
            gfi1_iface_blake3: compute_domain_blake3(GFI1_DIGEST_DOMAIN, seed.as_bytes()),
            effect_budget_blake3: compute_domain_blake3(BUDGET_DIGEST_DOMAIN, seed.as_bytes()),
            name,
            version,
            dependencies,
        }
    }
}

/// Offline deterministic package registry backed exclusively by `BTreeMap` for strictly deterministic iteration.
#[derive(Debug, Clone, Default)]
pub struct PackageRegistry {
    packages: BTreeMap<String, BTreeMap<SemVer, PackageManifest>>,
}

impl PackageRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_package(&mut self, manifest: PackageManifest) {
        self.packages
            .entry(manifest.name.clone())
            .or_default()
            .insert(manifest.version.clone(), manifest);
    }

    pub fn get_manifest(&self, name: &str, version: &SemVer) -> Option<&PackageManifest> {
        self.packages.get(name)?.get(version)
    }

    pub fn versions_of(&self, name: &str) -> Vec<SemVer> {
        self.packages
            .get(name)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn version_map(&self, name: &str) -> Option<&BTreeMap<SemVer, PackageManifest>> {
        self.packages.get(name)
    }
}

/// PubGrub learned conflict clause recording an incompatible set of `(slot -> version)` assignments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictClause {
    pub id: usize,
    pub forbidden_assignments: BTreeMap<String, SemVer>,
    pub reason: String,
}

/// A selected package node in the resolved dependency graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedNode {
    pub name: String,
    pub version: SemVer,
    /// Namespace isolation identifier (`pkg_<sanitized_name>_v<major>`) preventing orphan conflicts across major-version splits.
    pub namespace_id: String,
    /// Direct dependency map (dependency package name -> resolved target version).
    pub resolved_deps: BTreeMap<String, SemVer>,
}

/// Audit record for a diamond-dependency node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondEntry {
    pub package: String,
    pub dependents: BTreeSet<String>,
    pub resolved_versions: Vec<SemVer>,
    pub namespaces: Vec<String>,
    pub major_split_applied: bool,
}

/// Audit report for diamond-dependency isolation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiamondAuditReport {
    pub diamonds: Vec<DiamondEntry>,
    pub isolated_cleanly: bool,
}

/// Deterministic dependency graph produced by resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedGraph {
    /// Canonical node map keyed by `"{name}@{version}"`.
    pub nodes: BTreeMap<String, ResolvedNode>,
    /// Resolved root dependencies (package name -> version).
    pub root_resolved: BTreeMap<String, SemVer>,
    /// Conflict-backtracking clauses learned during resolution.
    pub learned_clauses: Vec<ConflictClause>,
    /// Diamond-dependency isolation audit report.
    pub diamond_report: DiamondAuditReport,
}

impl ResolvedGraph {
    /// Queries all selected versions of a package in the resolved graph in O(log N + k) via `BTreeMap::range` prefix lookup.
    pub fn versions_for(&self, name: &str) -> Vec<SemVer> {
        let mut prefix = String::with_capacity(name.len() + 1);
        prefix.push_str(name);
        prefix.push('@');
        self.nodes
            .range::<str, _>((
                std::ops::Bound::Included(prefix.as_str()),
                std::ops::Bound::Unbounded,
            ))
            .take_while(|(k, _)| k.starts_with(prefix.as_str()))
            .filter(|(_, n)| n.name == name)
            .map(|(_, n)| n.version.clone())
            .collect()
    }
}

/// Generates the canonical isolation namespace identifier: `pkg_<sanitized_name>_v<major>`.
pub fn canonical_namespace_id(name: &str, major: u64) -> String {
    let mut out = String::with_capacity(name.len() + 26);
    out.push_str("pkg_");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    let _ = write!(out, "_v{major}");
    out
}

/// Internal solver slot: `major_slot = None` in single-version mode, or `Some(major)` under major-version isolation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SlotKey {
    package: String,
    major_slot: Option<u64>,
}

impl SlotKey {
    fn label(&self) -> String {
        match self.major_slot {
            Some(m) => format!("{}#v{m}", self.package),
            None => self.package.clone(),
        }
    }
}

#[derive(Debug, Clone)]
struct Assignment {
    slot: SlotKey,
    version: SemVer,
    decision_level: usize,
}

/// Deterministic PubGrub dependency solver with conflict-clause learning/backtracking and diamond-isolation auditing.
#[derive(Debug, Clone)]
pub struct PubGrubResolver {
    policy: ResolutionPolicy,
}

impl PubGrubResolver {
    pub fn new(policy: ResolutionPolicy) -> Self {
        Self { policy }
    }

    pub fn with_default_policy() -> Self {
        Self::new(ResolutionPolicy::default())
    }

    /// Executes deterministic dependency resolution and diamond-isolation verification.
    pub fn resolve(
        &self,
        registry: &PackageRegistry,
        root_deps: &BTreeMap<String, VersionReq>,
    ) -> Result<ResolvedGraph, PkgError> {
        match self.solve_internal(registry, root_deps, false) {
            Ok(mut graph) => {
                let report = self.audit_diamond_isolation(&graph)?;
                graph.diamond_report = report;
                Ok(graph)
            }
            Err(single_err) => {
                if self.policy.allow_major_split.is_empty() {
                    return Err(single_err);
                }
                let mut graph = self.solve_internal(registry, root_deps, true)?;
                let report = self.audit_diamond_isolation(&graph)?;
                graph.diamond_report = report;
                Ok(graph)
            }
        }
    }

    /// Independently audits a resolved graph for diamond-dependency isolation and namespace uniqueness.
    pub fn audit_diamond_isolation(
        &self,
        graph: &ResolvedGraph,
    ) -> Result<DiamondAuditReport, PkgError> {
        let mut versions_by_pkg: BTreeMap<&str, Vec<&SemVer>> = BTreeMap::new();
        let mut namespaces_by_pkg: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut dependents_by_pkg: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
        let mut global_namespaces: BTreeSet<&str> = BTreeSet::new();

        for dep_name in graph.root_resolved.keys() {
            dependents_by_pkg
                .entry(dep_name.as_str())
                .or_default()
                .insert("<root>".to_string());
        }

        for node in graph.nodes.values() {
            versions_by_pkg
                .entry(node.name.as_str())
                .or_default()
                .push(&node.version);
            namespaces_by_pkg
                .entry(node.name.as_str())
                .or_default()
                .push(node.namespace_id.as_str());

            if !global_namespaces.insert(node.namespace_id.as_str()) {
                let versions = versions_by_pkg
                    .get(node.name.as_str())
                    .map(|vs| vs.iter().map(|v| (*v).clone()).collect())
                    .unwrap_or_default();
                return Err(PkgError::DiamondIsolationViolation {
                    code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                    package: node.name.clone(),
                    versions,
                    reason: format!("duplicate namespace `{}` detected", node.namespace_id),
                });
            }

            if !node.resolved_deps.is_empty() {
                let node_label = format!("{}@{}", node.name, node.version);
                for dep_name in node.resolved_deps.keys() {
                    dependents_by_pkg
                        .entry(dep_name.as_str())
                        .or_default()
                        .insert(node_label.clone());
                }
            }
        }

        let mut diamonds = Vec::with_capacity(versions_by_pkg.len());
        for (pkg, vers) in &versions_by_pkg {
            if vers.len() > 1 {
                if !self.policy.allow_major_split.contains(*pkg) {
                    return Err(PkgError::DiamondIsolationViolation {
                        code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                        package: (*pkg).to_string(),
                        versions: vers.iter().map(|v| (*v).clone()).collect(),
                        reason: "multiple versions resolved without allow_major_split policy"
                            .to_string(),
                    });
                }
                let mut seen_majors = BTreeSet::new();
                for v in vers {
                    if !seen_majors.insert(v.major) {
                        return Err(PkgError::DiamondIsolationViolation {
                            code: ERR_PKG_DIAMOND_ISOLATION.to_string(),
                            package: (*pkg).to_string(),
                            versions: vers.iter().map(|v| (*v).clone()).collect(),
                            reason: format!(
                                "conflicting versions share major version v{}",
                                v.major
                            ),
                        });
                    }
                }
            }

            let dependents = dependents_by_pkg.remove(pkg).unwrap_or_default();
            if dependents.len() >= 2 || vers.len() > 1 {
                let namespaces = namespaces_by_pkg
                    .get(pkg)
                    .map(|ns| ns.iter().map(|s| (*s).to_string()).collect())
                    .unwrap_or_default();
                diamonds.push(DiamondEntry {
                    package: (*pkg).to_string(),
                    dependents,
                    resolved_versions: vers.iter().map(|v| (*v).clone()).collect(),
                    namespaces,
                    major_split_applied: vers.len() > 1,
                });
            }
        }

        Ok(DiamondAuditReport {
            diamonds,
            isolated_cleanly: true,
        })
    }

    fn slot_for_req(
        &self,
        registry: &PackageRegistry,
        dep_name: &str,
        req: &VersionReq,
        enable_major_split: bool,
    ) -> SlotKey {
        if enable_major_split
            && self.policy.allow_major_split.contains(dep_name)
            && !req.is_empty()
            && let Some(ver_map) = registry.version_map(dep_name)
        {
            let mut single_major: Option<u64> = None;
            let mut multiple = false;
            for (v, _) in ver_map.range(req.bound_range()) {
                match single_major {
                    None => single_major = Some(v.major),
                    Some(m) if m != v.major => {
                        multiple = true;
                        break;
                    }
                    Some(_) => {}
                }
            }
            if !multiple && let Some(major) = single_major {
                return SlotKey {
                    package: dep_name.to_string(),
                    major_slot: Some(major),
                };
            }
        }
        SlotKey {
            package: dep_name.to_string(),
            major_slot: None,
        }
    }

    fn solve_internal(
        &self,
        registry: &PackageRegistry,
        root_deps: &BTreeMap<String, VersionReq>,
        enable_major_split: bool,
    ) -> Result<ResolvedGraph, PkgError> {
        let mut assignments: Vec<Assignment> = Vec::with_capacity(root_deps.len());
        let mut assigned_by_slot: BTreeMap<SlotKey, SemVer> = BTreeMap::new();
        let mut assigned_by_label: BTreeMap<String, SemVer> = BTreeMap::new();
        let mut learned_clauses: Vec<ConflictClause> = Vec::new();
        let mut clause_index_by_id: BTreeMap<usize, usize> = BTreeMap::new();
        let mut learned_clause_dedup: BTreeSet<BTreeMap<String, SemVer>> = BTreeSet::new();
        let mut clauses_by_assignment: BTreeMap<String, BTreeMap<SemVer, Vec<usize>>> =
            BTreeMap::new();
        let mut next_clause_id: usize = 1;

        loop {
            // 1. Collect all active constraints from root dependencies and assigned nodes: `slot -> BTreeMap<source_slot_opt, &VersionReq>`.
            let mut active_reqs: BTreeMap<SlotKey, BTreeMap<Option<SlotKey>, &VersionReq>> =
                BTreeMap::new();

            for (dep_name, req) in root_deps {
                let slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
                active_reqs.entry(slot).or_default().insert(None, req);
            }

            for assigned in &assignments {
                if let Some(manifest) =
                    registry.get_manifest(&assigned.slot.package, &assigned.version)
                {
                    for (dep_name, req) in &manifest.dependencies {
                        let dep_slot =
                            self.slot_for_req(registry, dep_name, req, enable_major_split);
                        active_reqs
                            .entry(dep_slot)
                            .or_default()
                            .insert(Some(assigned.slot.clone()), req);
                    }
                }
            }

            // 2. Unit-propagation consistency check: detect conflicts between assigned nodes and newly introduced constraints (O(log A) slot lookup).
            let mut conflict_found: Option<(BTreeMap<String, SemVer>, String)> = None;
            'check_assigned: for assigned in &assignments {
                if let Some(reqs) = active_reqs.get(&assigned.slot) {
                    for (source_opt, req) in reqs {
                        if !req.matches(&assigned.version) {
                            let mut forbidden = BTreeMap::new();
                            forbidden.insert(assigned.slot.label(), assigned.version.clone());
                            let reason = match source_opt {
                                Some(src_slot) => {
                                    if let Some(src_ver) = assigned_by_slot.get(src_slot) {
                                        forbidden.insert(src_slot.label(), src_ver.clone());
                                        format!(
                                            "{}@{} requires {} {}, incompatible with {}@{}",
                                            src_slot.package,
                                            src_ver,
                                            assigned.slot.package,
                                            req,
                                            assigned.slot.package,
                                            assigned.version
                                        )
                                    } else {
                                        format!(
                                            "{} {} incompatible with {}@{}",
                                            assigned.slot.package,
                                            req,
                                            assigned.slot.package,
                                            assigned.version
                                        )
                                    }
                                }
                                None => format!(
                                    "<root> requires {} {}, incompatible with {}@{}",
                                    assigned.slot.package,
                                    req,
                                    assigned.slot.package,
                                    assigned.version
                                ),
                            };
                            conflict_found = Some((forbidden, reason));
                            break 'check_assigned;
                        }
                    }
                }
            }

            if let Some((forbidden, reason)) = conflict_found {
                record_conflict_clause(
                    &mut learned_clauses,
                    &mut clause_index_by_id,
                    &mut learned_clause_dedup,
                    &mut clauses_by_assignment,
                    &mut next_clause_id,
                    &forbidden,
                    &reason,
                );

                if !backjump(
                    &mut assignments,
                    &mut assigned_by_slot,
                    &mut assigned_by_label,
                    &forbidden,
                ) {
                    return Err(PkgError::ResolutionConflict {
                        code: ERR_PKG_CONFLICT.to_string(),
                        explanation: reason,
                        conflict_clauses: learned_clauses,
                    });
                }
                continue;
            }

            // 3. Select the unassigned active slot with the fewest candidates (canonical SlotKey tie-break via BTreeMap order).
            let mut best_undecided: Option<BestUndecided<'_>> = None;

            for (slot, reqs) in &active_reqs {
                if assigned_by_slot.contains_key(slot) {
                    continue;
                }
                let mut combined = VersionReq::any();
                for req in reqs.values() {
                    combined = combined.intersect(req);
                }

                let mut candidates = Vec::new();
                let mut blocking_clause_ids = BTreeSet::new();

                if !combined.is_empty()
                    && let Some(ver_map) = registry.version_map(&slot.package)
                {
                    candidates.reserve(ver_map.len());
                    let slot_label = slot.label();
                    let slot_clauses = clauses_by_assignment.get(slot_label.as_str());
                    for (ver, _) in ver_map.range(combined.bound_range()) {
                        if let Some(m) = slot.major_slot
                            && ver.major != m
                        {
                            continue;
                        }
                        if let Some(by_ver) = slot_clauses
                            && let Some(cid) = find_blocking_clause(
                                slot_label.as_str(),
                                ver,
                                &assigned_by_label,
                                &learned_clauses,
                                by_ver,
                            )
                        {
                            blocking_clause_ids.insert(cid);
                            continue;
                        }
                        candidates.push(ver.clone());
                    }
                }

                let cand_len = candidates.len();
                let is_better = match &best_undecided {
                    None => true,
                    Some(best) => cand_len < best.candidate_count,
                };
                if is_better {
                    if let SelectionStrategy::HighestCompatible = self.policy.strategy {
                        candidates.reverse();
                    }
                    best_undecided = Some(BestUndecided {
                        candidate_count: cand_len,
                        slot,
                        combined_req: combined,
                        candidates,
                        blocking_clause_ids,
                    });
                    if cand_len == 0 {
                        break;
                    }
                }
            }

            let Some(best) = best_undecided else {
                break;
            };
            let target_slot_ref = best.slot;
            let combined_req = best.combined_req;
            let candidates = best.candidates;
            let blocking_clause_ids = best.blocking_clause_ids;
            let target_slot = target_slot_ref.clone();

            if let Some(chosen_ver) = candidates.into_iter().next() {
                let next_level = assignments
                    .last()
                    .map(|a| a.decision_level + 1)
                    .unwrap_or(1);
                assigned_by_slot.insert(target_slot.clone(), chosen_ver.clone());
                assigned_by_label.insert(target_slot.label(), chosen_ver.clone());
                assignments.push(Assignment {
                    slot: target_slot,
                    version: chosen_ver,
                    decision_level: next_level,
                });
                continue;
            }

            // 4. Empty candidate set: synthesize a learned conflict clause from active dependency sources and blocking clauses, then backtrack (O(log N) lookups).
            let mut forbidden: BTreeMap<String, SemVer> = BTreeMap::new();
            if let Some(reqs) = active_reqs.get(&target_slot) {
                for src_slot in reqs.keys().flatten() {
                    if let Some(ver) = assigned_by_slot.get(src_slot) {
                        forbidden.insert(src_slot.label(), ver.clone());
                    }
                }
            }
            let target_label = target_slot.label();
            for cid in blocking_clause_ids {
                if let Some(&clause_idx) = clause_index_by_id.get(&cid)
                    && let Some(clause) = learned_clauses.get(clause_idx)
                {
                    for (k, v) in &clause.forbidden_assignments {
                        if k != &target_label {
                            forbidden.insert(k.clone(), v.clone());
                        }
                    }
                }
            }

            let reason = if combined_req.is_empty() {
                format!(
                    "conflicting version requirements for `{}` intersect to empty set",
                    target_slot.package
                )
            } else {
                format!(
                    "no compatible version of `{}` satisfies `{combined_req}`",
                    target_slot.package
                )
            };

            record_conflict_clause(
                &mut learned_clauses,
                &mut clause_index_by_id,
                &mut learned_clause_dedup,
                &mut clauses_by_assignment,
                &mut next_clause_id,
                &forbidden,
                &reason,
            );

            if forbidden.is_empty()
                || !backjump(
                    &mut assignments,
                    &mut assigned_by_slot,
                    &mut assigned_by_label,
                    &forbidden,
                )
            {
                return Err(PkgError::ResolutionConflict {
                    code: ERR_PKG_CONFLICT.to_string(),
                    explanation: reason,
                    conflict_clauses: learned_clauses,
                });
            }
        }

        // 5. Build the final deterministic `ResolvedGraph` reusing the maintained `assigned_by_slot` index.
        let mut root_resolved = BTreeMap::new();
        for (dep_name, req) in root_deps {
            let slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
            if let Some(ver) = assigned_by_slot.get(&slot) {
                root_resolved.insert(dep_name.clone(), ver.clone());
            }
        }

        let mut nodes = BTreeMap::new();
        for (slot, ver) in &assigned_by_slot {
            let mut resolved_deps = BTreeMap::new();
            if let Some(manifest) = registry.get_manifest(&slot.package, ver) {
                for (dep_name, req) in &manifest.dependencies {
                    let dep_slot = self.slot_for_req(registry, dep_name, req, enable_major_split);
                    if let Some(dep_ver) = assigned_by_slot.get(&dep_slot) {
                        resolved_deps.insert(dep_name.clone(), dep_ver.clone());
                    }
                }
            }
            let key = format!("{}@{}", slot.package, ver);
            nodes.insert(
                key,
                ResolvedNode {
                    name: slot.package.clone(),
                    version: ver.clone(),
                    namespace_id: canonical_namespace_id(&slot.package, ver.major),
                    resolved_deps,
                },
            );
        }

        Ok(ResolvedGraph {
            nodes,
            root_resolved,
            learned_clauses,
            diamond_report: DiamondAuditReport {
                diamonds: Vec::new(),
                isolated_cleanly: true,
            },
        })
    }
}

fn record_conflict_clause(
    learned_clauses: &mut Vec<ConflictClause>,
    clause_index_by_id: &mut BTreeMap<usize, usize>,
    learned_clause_dedup: &mut BTreeSet<BTreeMap<String, SemVer>>,
    clauses_by_assignment: &mut BTreeMap<String, BTreeMap<SemVer, Vec<usize>>>,
    next_clause_id: &mut usize,
    forbidden: &BTreeMap<String, SemVer>,
    reason: &str,
) {
    if learned_clause_dedup.contains(forbidden) {
        return;
    }
    learned_clause_dedup.insert(forbidden.clone());
    let clause_idx = learned_clauses.len();
    let clause_id = *next_clause_id;
    *next_clause_id += 1;
    clause_index_by_id.insert(clause_id, clause_idx);
    for (slot_label, ver) in forbidden {
        clauses_by_assignment
            .entry(slot_label.clone())
            .or_default()
            .entry(ver.clone())
            .or_default()
            .push(clause_idx);
    }
    learned_clauses.push(ConflictClause {
        id: clause_id,
        forbidden_assignments: forbidden.clone(),
        reason: reason.to_string(),
    });
}

fn find_blocking_clause(
    candidate_label: &str,
    candidate_ver: &SemVer,
    assigned_by_label: &BTreeMap<String, SemVer>,
    learned_clauses: &[ConflictClause],
    clauses_for_slot: &BTreeMap<SemVer, Vec<usize>>,
) -> Option<usize> {
    let candidate_clauses = clauses_for_slot.get(candidate_ver)?;

    for &clause_idx in candidate_clauses {
        let Some(clause) = learned_clauses.get(clause_idx) else {
            continue;
        };
        let mut all_matched = true;
        for (slot_label, ver) in &clause.forbidden_assignments {
            if slot_label.as_str() == candidate_label {
                if ver != candidate_ver {
                    all_matched = false;
                    break;
                }
            } else if assigned_by_label.get(slot_label) != Some(ver) {
                all_matched = false;
                break;
            }
        }
        if all_matched {
            return Some(clause.id);
        }
    }
    None
}

fn backjump(
    assignments: &mut Vec<Assignment>,
    assigned_by_slot: &mut BTreeMap<SlotKey, SemVer>,
    assigned_by_label: &mut BTreeMap<String, SemVer>,
    forbidden: &BTreeMap<String, SemVer>,
) -> bool {
    let target_idx = assignments.iter().enumerate().rev().find_map(|(idx, a)| {
        let label = a.slot.label();
        match forbidden.get(&label) {
            Some(v) if *v == a.version => Some(idx),
            _ => None,
        }
    });

    match target_idx {
        Some(idx) => {
            while assignments.len() > idx {
                if let Some(removed) = assignments.pop() {
                    assigned_by_slot.remove(&removed.slot);
                    assigned_by_label.remove(&removed.slot.label());
                }
            }
            true
        }
        None => false,
    }
}

