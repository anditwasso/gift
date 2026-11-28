//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use super::{GiftManifest, ManifestError, parse_gift_toml};

/// Multi-package workspace dependency DAG with deterministic Kahn topological sorting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkspaceGraph {
    packages: BTreeMap<String, GiftManifest>,
    workspace_members: BTreeSet<String>,
}

impl WorkspaceGraph {
    /// Creates an empty workspace dependency graph.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a single package manifest into the graph.
    pub fn add_package(&mut self, manifest: GiftManifest) -> Result<(), ManifestError> {
        let pkg_name = manifest
            .package
            .as_ref()
            .map(|p| p.name.clone())
            .ok_or_else(|| {
                ManifestError::parse_global(
                    "cannot add virtual manifest without [package] to WorkspaceGraph",
                )
            })?;

        if self.packages.contains_key(&pkg_name) {
            return Err(ManifestError::parse_global(format!(
                "duplicate package '{pkg_name}' in workspace graph"
            )));
        }

        self.packages.insert(pkg_name, manifest);
        Ok(())
    }

    /// Builds a `WorkspaceGraph` from an optional root manifest and a map of
    /// `member_path -> GiftManifest`.
    ///
    /// Verifies that every active member listed in `[workspace].members` exists in
    /// `member_manifests`, returning `E-PKG-MISSING-MEMBER` if any member is absent.
    pub fn from_manifests(
        root: Option<&GiftManifest>,
        member_manifests: &BTreeMap<String, GiftManifest>,
    ) -> Result<Self, ManifestError> {
        let mut graph = Self::new();

        if let Some(root_manifest) = root {
            if let Some(ws) = &root_manifest.workspace {
                let excluded: BTreeSet<&str> = ws.exclude.iter().map(String::as_str).collect();
                for member_path in &ws.members {
                    if excluded.contains(member_path.as_str()) {
                        continue;
                    }
                    let member_manifest = member_manifests.get(member_path).ok_or_else(|| {
                        ManifestError::missing_member(
                            member_path,
                            "declared in [workspace].members but manifest was not provided",
                        )
                    })?;
                    graph.workspace_members.insert(member_path.clone());
                    graph.add_package(member_manifest.clone())?;
                }
            }
            if root_manifest.package.is_some() {
                graph.add_package(root_manifest.clone())?;
            }
        } else {
            for (member_path, manifest) in member_manifests {
                graph.workspace_members.insert(member_path.clone());
                graph.add_package(manifest.clone())?;
            }
        }

        graph.validate_local_dependencies()?;
        Ok(graph)
    }

    /// Convenience loader that parses raw TOML strings for the optional root manifest
    /// and member manifests, then constructs the `WorkspaceGraph`.
    pub fn from_toml_sources(
        root_toml: Option<&str>,
        member_tomls: &BTreeMap<String, String>,
    ) -> Result<Self, ManifestError> {
        let root_manifest = match root_toml {
            Some(src) => Some(parse_gift_toml(src)?),
            None => None,
        };

        let mut parsed_members = BTreeMap::new();
        for (member_path, src) in member_tomls {
            let manifest = parse_gift_toml(src)?;
            parsed_members.insert(member_path.clone(), manifest);
        }

        Self::from_manifests(root_manifest.as_ref(), &parsed_members)
    }

    /// Returns the registered package manifests in deterministic lexicographical order.
    pub fn packages(&self) -> &BTreeMap<String, GiftManifest> {
        &self.packages
    }

    /// Returns the active workspace member paths loaded into the graph.
    pub fn workspace_members(&self) -> &BTreeSet<String> {
        &self.workspace_members
    }

    /// Ensures every local `path` dependency resolves to a package present in the graph.
    pub fn validate_local_dependencies(&self) -> Result<(), ManifestError> {
        for (pkg_name, manifest) in &self.packages {
            for (dep_name, spec) in &manifest.dependencies {
                if spec.path.is_some() && !self.packages.contains_key(dep_name) {
                    return Err(ManifestError::missing_member(
                        dep_name,
                        format!(
                            "referenced as path dependency by package '{pkg_name}' (path = '{}')",
                            spec.path.as_deref().unwrap_or("")
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Runs Kahn's topological sort over workspace packages with deterministic
    /// lexicographical tie-breaking.
    ///
    /// Dependencies appear before their dependents in the returned build order.
    /// Returns `E-PKG-MISSING-MEMBER` if a local path dependency is unresolved, or
    /// `E-PKG-CYCLE` if any cycle exists in the dependency DAG.
    pub fn resolve_build_order(&self) -> Result<Vec<String>, ManifestError> {
        self.validate_local_dependencies()?;

        // `in_degree[pkg]` = number of workspace packages that `pkg` depends on.
        // `dependents[dep]` = workspace packages that depend on `dep`.
        let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
        let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut workspace_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for pkg_name in self.packages.keys() {
            in_degree.insert(pkg_name.clone(), 0);
            dependents.insert(pkg_name.clone(), BTreeSet::new());
            workspace_deps.insert(pkg_name.clone(), BTreeSet::new());
        }

        for (pkg_name, manifest) in &self.packages {
            for dep_name in manifest.dependencies.keys() {
                if self.packages.contains_key(dep_name)
                    && let Some(deps) = workspace_deps.get_mut(pkg_name)
                    && deps.insert(dep_name.clone())
                {
                    if let Some(deg) = in_degree.get_mut(pkg_name) {
                        *deg += 1;
                    }
                    if let Some(rev) = dependents.get_mut(dep_name) {
                        rev.insert(pkg_name.clone());
                    }
                }
            }
        }

        let mut ready: BTreeSet<String> = BTreeSet::new();
        for (pkg_name, &deg) in &in_degree {
            if deg == 0 {
                ready.insert(pkg_name.clone());
            }
        }

        let mut build_order = Vec::with_capacity(self.packages.len());
        while let Some(current) = ready.pop_first() {
            build_order.push(current.clone());
            if let Some(rev_nodes) = dependents.get(&current) {
                for dependent in rev_nodes {
                    if let Some(deg) = in_degree.get_mut(dependent) {
                        *deg -= 1;
                        if *deg == 0 {
                            ready.insert(dependent.clone());
                        }
                    }
                }
            }
        }

        if build_order.len() != self.packages.len() {
            let remaining: BTreeSet<String> = in_degree
                .into_iter()
                .filter_map(|(name, deg)| if deg > 0 { Some(name) } else { None })
                .collect();
            let cycle = extract_deterministic_cycle(&remaining, &workspace_deps);
            return Err(ManifestError::cycle(&cycle));
        }

        Ok(build_order)
    }
}

fn extract_deterministic_cycle(
    remaining: &BTreeSet<String>,
    workspace_deps: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let Some(mut current) = remaining.iter().next().cloned() else {
        return Vec::new();
    };
    let mut visited_at: BTreeMap<String, usize> = BTreeMap::new();
    let mut path: Vec<String> = Vec::new();

    loop {
        if let Some(&start_idx) = visited_at.get(&current) {
            let mut cycle = path[start_idx..].to_vec();
            cycle.push(current);
            return cycle;
        }
        visited_at.insert(current.clone(), path.len());
        path.push(current.clone());

        if let Some(next) = workspace_deps
            .get(&current)
            .and_then(|deps| deps.iter().find(|d| remaining.contains(*d)))
        {
            current = next.clone();
        } else {
            return remaining.iter().cloned().collect();
        }
    }
}
