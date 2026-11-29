// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

//! Protocol-aligned `pubgrub` (`0.4.0`) offline dependency solver bridge
//! (`#[cfg(feature = "sota-wheels")]`).
//!
//! Bridges Gift's `PackageRegistry`, `SemVer`, `VersionReq`, and `SelectionStrategy`
//! to `pubgrub::DependencyProvider`, `pubgrub::OfflineDependencyProvider`,
//! `pubgrub::Ranges<SemVer>`, and `pubgrub::resolve`.

use super::{
    ERR_PKG_CONFLICT, PackageManifest, PackageRegistry, PkgError, SelectionStrategy, SemVer,
    VersionBound, VersionReq,
};
use pubgrub::{
    DefaultStringReporter, Dependencies, DependencyProvider, OfflineDependencyProvider,
    PackageResolutionStatistics, PubGrubError, Ranges, Reporter, resolve,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::convert::Infallible;
use std::ops::Bound;

const VIRTUAL_ROOT_PACKAGE: &str = "__gift_virtual_root__";

/// Converts a Gift [`VersionReq`] interval into a [`pubgrub::Ranges<SemVer>`].
pub fn version_req_to_pubgrub_ranges(req: &VersionReq) -> Ranges<SemVer> {
    if req.is_empty() {
        return Ranges::empty();
    }
    let lo = match &req.lower {
        VersionBound::Unbounded => Bound::Unbounded,
        VersionBound::Included(v) => Bound::Included(v.clone()),
        VersionBound::Excluded(v) => Bound::Excluded(v.clone()),
    };
    let hi = match &req.upper {
        VersionBound::Unbounded => Bound::Unbounded,
        VersionBound::Included(v) => Bound::Included(v.clone()),
        VersionBound::Excluded(v) => Bound::Excluded(v.clone()),
    };
    Ranges::from_range_bounds((lo, hi))
}

/// Offline `pubgrub::DependencyProvider` backed by `pubgrub::OfflineDependencyProvider`
/// with deterministic `BTreeSet` version ordering supporting both `HighestCompatible`
/// and `MinimalVersionSelection`.
#[derive(Debug, Clone)]
pub struct GiftOfflinePubGrubProvider {
    inner: OfflineDependencyProvider<String, Ranges<SemVer>>,
    versions_by_pkg: BTreeMap<String, BTreeSet<SemVer>>,
    strategy: SelectionStrategy,
}

impl GiftOfflinePubGrubProvider {
    /// Creates an empty provider with the specified [`SelectionStrategy`].
    pub fn new(strategy: SelectionStrategy) -> Self {
        Self {
            inner: OfflineDependencyProvider::new(),
            versions_by_pkg: BTreeMap::new(),
            strategy,
        }
    }

    /// Registers a single [`PackageManifest`] into the provider.
    pub fn add_manifest(&mut self, manifest: &PackageManifest) {
        let deps: Vec<(String, Ranges<SemVer>)> = manifest
            .dependencies
            .iter()
            .map(|(dep, req)| (dep.clone(), version_req_to_pubgrub_ranges(req)))
            .collect();
        self.versions_by_pkg
            .entry(manifest.name.clone())
            .or_default()
            .insert(manifest.version.clone());
        self.inner
            .add_dependencies(manifest.name.clone(), manifest.version.clone(), deps);
    }

    /// Registers raw `(package, version, dependencies)` directly into the provider.
    pub fn add_raw_dependencies<I>(&mut self, package: impl Into<String>, version: SemVer, deps: I)
    where
        I: IntoIterator<Item = (String, VersionReq)>,
    {
        let pkg = package.into();
        let converted: Vec<(String, Ranges<SemVer>)> = deps
            .into_iter()
            .map(|(name, req)| (name, version_req_to_pubgrub_ranges(&req)))
            .collect();
        self.versions_by_pkg
            .entry(pkg.clone())
            .or_default()
            .insert(version.clone());
        self.inner.add_dependencies(pkg, version, converted);
    }

    /// Populates a provider from the transitive closure of `root_deps` inside `registry`.
    pub fn from_registry_roots(
        registry: &PackageRegistry,
        root_deps: &BTreeMap<String, VersionReq>,
        strategy: SelectionStrategy,
    ) -> Self {
        let mut provider = Self::new(strategy);
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut queue: VecDeque<String> = root_deps.keys().cloned().collect();

        while let Some(pkg) = queue.pop_front() {
            if !visited.insert(pkg.clone()) {
                continue;
            }
            for ver in registry.versions_of(&pkg) {
                if let Some(manifest) = registry.get_manifest(&pkg, &ver) {
                    provider.add_manifest(manifest);
                    for dep_name in manifest.dependencies.keys() {
                        if !visited.contains(dep_name) {
                            queue.push_back(dep_name.clone());
                        }
                    }
                }
            }
        }

        let root_version = SemVer::new(0, 0, 0);
        provider.add_raw_dependencies(
            VIRTUAL_ROOT_PACKAGE,
            root_version,
            root_deps
                .iter()
                .map(|(name, req)| (name.clone(), req.clone())),
        );
        provider
    }

    /// Resolves dependencies starting from `root_pkg @ root_ver` via `pubgrub::resolve`.
    pub fn resolve_package(
        &self,
        root_pkg: &str,
        root_ver: SemVer,
    ) -> Result<BTreeMap<String, SemVer>, PkgError> {
        match resolve(self, root_pkg.to_string(), root_ver) {
            Ok(selected) => {
                let mut out = BTreeMap::new();
                for (pkg, ver) in selected {
                    out.insert(pkg, ver);
                }
                Ok(out)
            }
            Err(PubGrubError::NoSolution(mut tree)) => {
                tree.collapse_no_versions();
                let explanation = DefaultStringReporter::report(&tree);
                Err(PkgError::ResolutionConflict {
                    code: ERR_PKG_CONFLICT.to_string(),
                    explanation,
                    conflict_clauses: Vec::new(),
                })
            }
            Err(other) => Err(PkgError::ResolutionConflict {
                code: ERR_PKG_CONFLICT.to_string(),
                explanation: other.to_string(),
                conflict_clauses: Vec::new(),
            }),
        }
    }

    /// Exposes the underlying [`OfflineDependencyProvider`].
    pub fn as_offline_provider(&self) -> &OfflineDependencyProvider<String, Ranges<SemVer>> {
        &self.inner
    }
}

impl DependencyProvider for GiftOfflinePubGrubProvider {
    type P = String;
    type V = SemVer;
    type VS = Ranges<SemVer>;
    type M = String;
    type Err = Infallible;
    type Priority =
        <OfflineDependencyProvider<String, Ranges<SemVer>> as DependencyProvider>::Priority;

    fn prioritize(
        &self,
        package: &Self::P,
        range: &Self::VS,
        package_conflicts_counts: &PackageResolutionStatistics,
    ) -> Self::Priority {
        self.inner
            .prioritize(package, range, package_conflicts_counts)
    }

    fn choose_version(
        &self,
        package: &Self::P,
        range: &Self::VS,
    ) -> Result<Option<Self::V>, Self::Err> {
        match self.strategy {
            SelectionStrategy::HighestCompatible => self.inner.choose_version(package, range),
            SelectionStrategy::MinimalVersionSelection => {
                let chosen = self
                    .versions_by_pkg
                    .get(package)
                    .and_then(|vers| vers.iter().find(|v| range.contains(v)).cloned());
                Ok(chosen)
            }
        }
    }

    fn get_dependencies(
        &self,
        package: &Self::P,
        version: &Self::V,
    ) -> Result<Dependencies<Self::P, Self::VS, Self::M>, Self::Err> {
        self.inner.get_dependencies(package, version)
    }
}

/// Resolves a `root_deps` map against `registry` using the real `pubgrub::resolve` solver.
pub fn resolve_with_pubgrub(
    registry: &PackageRegistry,
    root_deps: &BTreeMap<String, VersionReq>,
    strategy: SelectionStrategy,
) -> Result<BTreeMap<String, SemVer>, PkgError> {
    let provider = GiftOfflinePubGrubProvider::from_registry_roots(registry, root_deps, strategy);
    let mut selected = provider.resolve_package(VIRTUAL_ROOT_PACKAGE, SemVer::new(0, 0, 0))?;
    selected.remove(VIRTUAL_ROOT_PACKAGE);
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pkg_resolver::PackageManifest;

    fn sample_registry() -> PackageRegistry {
        let mut reg = PackageRegistry::new();
        reg.add_package(PackageManifest::new(
            "http",
            SemVer::new(1, 0, 0),
            BTreeMap::from([("tls".to_string(), VersionReq::parse("^1.0.0").expect("req"))]),
        ));
        reg.add_package(PackageManifest::new(
            "http",
            SemVer::new(1, 2, 0),
            BTreeMap::from([("tls".to_string(), VersionReq::parse("^1.1.0").expect("req"))]),
        ));
        reg.add_package(PackageManifest::new(
            "tls",
            SemVer::new(1, 0, 0),
            BTreeMap::new(),
        ));
        reg.add_package(PackageManifest::new(
            "tls",
            SemVer::new(1, 1, 5),
            BTreeMap::new(),
        ));
        reg
    }

    #[test]
    fn pubgrub_bridge_resolves_highest_and_minimal_strategies() {
        let reg = sample_registry();
        let root_deps = BTreeMap::from([(
            "http".to_string(),
            VersionReq::parse("^1.0.0").expect("req"),
        )]);

        let highest = resolve_with_pubgrub(&reg, &root_deps, SelectionStrategy::HighestCompatible)
            .expect("highest resolution");
        assert_eq!(highest.get("http"), Some(&SemVer::new(1, 2, 0)));
        assert_eq!(highest.get("tls"), Some(&SemVer::new(1, 1, 5)));

        let minimal =
            resolve_with_pubgrub(&reg, &root_deps, SelectionStrategy::MinimalVersionSelection)
                .expect("minimal resolution");
        assert_eq!(minimal.get("http"), Some(&SemVer::new(1, 0, 0)));
        assert_eq!(minimal.get("tls"), Some(&SemVer::new(1, 0, 0)));
    }

    #[test]
    fn pubgrub_bridge_reports_conflict_with_err_pkg_conflict() {
        let mut reg = sample_registry();
        reg.add_package(PackageManifest::new(
            "tls",
            SemVer::new(2, 0, 0),
            BTreeMap::new(),
        ));
        let root_deps = BTreeMap::from([
            (
                "http".to_string(),
                VersionReq::parse("=1.2.0").expect("req"),
            ),
            ("tls".to_string(), VersionReq::parse("^2.0.0").expect("req")),
        ]);

        let err = resolve_with_pubgrub(&reg, &root_deps, SelectionStrategy::HighestCompatible)
            .expect_err("must report pubgrub conflict");
        assert_eq!(err.code(), ERR_PKG_CONFLICT);
    }

    #[test]
    fn version_req_to_ranges_preserves_bounds_and_emptiness() {
        let empty = version_req_to_pubgrub_ranges(&VersionReq::empty());
        assert!(empty.is_empty());

        let caret = VersionReq::parse("^1.2.0").expect("caret");
        let ranges = version_req_to_pubgrub_ranges(&caret);
        assert!(ranges.contains(&SemVer::new(1, 2, 0)));
        assert!(ranges.contains(&SemVer::new(1, 9, 9)));
        assert!(!ranges.contains(&SemVer::new(2, 0, 0)));
        assert!(!ranges.contains(&SemVer::new(1, 1, 9)));
    }
}
