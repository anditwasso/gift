//! Minimal Version Selection (MVS), `GFCAS2-Pkg` content-addressed lockfile,
//! supply-chain Effect Manifest gate, and offline sysroot manager.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::hash::sha256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self { major, minor, patch }
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSpec {
    pub name: String,
    pub version: SemVer,
    pub source_hash: [u8; 32],
    pub deps: Vec<(String, SemVer)>,
    /// Declared effect capabilities (e.g. `"port Net"`, `"port Fs"`).
    pub declared_effects: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PkgError {
    UnauthorizedEffect { pkg: String, effect: String },
    MajorVersionDiamondConflict { pkg: String, v1: SemVer, v2: SemVer },
    MissingPackage(String),
}

/// Two-phase Minimal Version Selection (MVS) with cycle guard:
/// - Phase 1 computes the maximum-minimum satisfying version per `(package_name, major_version)`.
/// - Phase 2 walks only dependencies reachable from `root_deps` using Phase 1's final versions,
///   pruning orphaned transitive dependencies from upgraded packages, detecting major-version
///   diamond conflicts on the reachable graph, and enforcing the supply-chain Effect Manifest.
pub fn resolve_mvs(
    root_deps: &[(String, SemVer)],
    registry: &[PackageSpec],
    allowed_effects: &BTreeSet<String>,
) -> Result<BTreeMap<String, PackageSpec>, PkgError> {
    // Phase 1: compute max-minimum version per (name, major) with cycle guard.
    let mut phase1_selected: BTreeMap<(String, u32), PackageSpec> = BTreeMap::new();
    let mut expanded: BTreeSet<(String, SemVer)> = BTreeSet::new();
    let mut worklist: Vec<(String, SemVer)> = root_deps.to_vec();

    while let Some((name, min_ver)) = worklist.pop() {
        let candidate = registry
            .iter()
            .filter(|p| p.name == name && p.version.major == min_ver.major && p.version >= min_ver)
            .min_by_key(|p| p.version)
            .cloned()
            .ok_or_else(|| PkgError::MissingPackage(name.clone()))?;

        let key = (name, candidate.version.major);
        if let Some(existing) = phase1_selected.get(&key)
            && candidate.version <= existing.version
        {
            continue;
        }

        if expanded.insert((candidate.name.clone(), candidate.version)) {
            for dep in &candidate.deps {
                worklist.push(dep.clone());
            }
        }
        phase1_selected.insert(key, candidate);
    }

    // Phase 2: walk reachable deps from root_deps using final Phase-1 versions,
    // pruning orphaned transitive deps from upgraded packages and guarding against cycles.
    let mut final_selected: BTreeMap<String, PackageSpec> = BTreeMap::new();
    let mut visited: BTreeSet<(String, u32)> = BTreeSet::new();
    let mut queue: Vec<(String, u32)> = root_deps
        .iter()
        .map(|(name, ver)| (name.clone(), ver.major))
        .collect();

    while let Some((name, major)) = queue.pop() {
        let key = (name.clone(), major);
        if !visited.insert(key.clone()) {
            continue;
        }

        let pkg = phase1_selected
            .get(&key)
            .cloned()
            .ok_or_else(|| PkgError::MissingPackage(name.clone()))?;

        if let Some(existing) = final_selected.get(&name)
            && existing.version.major != pkg.version.major
        {
            return Err(PkgError::MajorVersionDiamondConflict {
                pkg: name,
                v1: existing.version,
                v2: pkg.version,
            });
        }

        // Supply-chain Effect Manifest check on reachable final packages.
        for eff in &pkg.declared_effects {
            if !allowed_effects.contains(eff) {
                return Err(PkgError::UnauthorizedEffect {
                    pkg: pkg.name.clone(),
                    effect: eff.clone(),
                });
            }
        }

        for (dep_name, dep_ver) in &pkg.deps {
            let dep_key = (dep_name.clone(), dep_ver.major);
            if !visited.contains(&dep_key) {
                queue.push(dep_key);
            }
        }

        final_selected.insert(name, pkg);
    }

    Ok(final_selected)
}

/// Compute content-addressed `GFCAS2-Pkg` lockfile digest over resolved packages,
/// including sorted `deps` and sorted `declared_effects` so manifest or effect
/// tampering deterministically changes the lock digest.
pub fn compute_gfcas2_lock_digest(resolved: &BTreeMap<String, PackageSpec>) -> [u8; 32] {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GFCAS2-PKG-V1\0");
    buf.extend_from_slice(&(resolved.len() as u64).to_le_bytes());

    for (name, pkg) in resolved {
        buf.extend_from_slice(&(name.len() as u64).to_le_bytes());
        buf.extend_from_slice(name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&pkg.version.major.to_le_bytes());
        buf.extend_from_slice(&pkg.version.minor.to_le_bytes());
        buf.extend_from_slice(&pkg.version.patch.to_le_bytes());
        buf.extend_from_slice(&pkg.source_hash);

        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        buf.extend_from_slice(&(sorted_deps.len() as u64).to_le_bytes());
        for (dep_name, dep_ver) in &sorted_deps {
            buf.extend_from_slice(&(dep_name.len() as u64).to_le_bytes());
            buf.extend_from_slice(dep_name.as_bytes());
            buf.push(0);
            buf.extend_from_slice(&dep_ver.major.to_le_bytes());
            buf.extend_from_slice(&dep_ver.minor.to_le_bytes());
            buf.extend_from_slice(&dep_ver.patch.to_le_bytes());
        }

        // BTreeSet iteration is already canonically sorted.
        buf.extend_from_slice(&(pkg.declared_effects.len() as u64).to_le_bytes());
        for eff in &pkg.declared_effects {
            buf.extend_from_slice(&(eff.len() as u64).to_le_bytes());
            buf.extend_from_slice(eff.as_bytes());
            buf.push(0);
        }
    }

    sha256(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pkg(
        name: &str,
        ver: SemVer,
        hash_byte: u8,
        deps: Vec<(&str, SemVer)>,
        effects: Vec<&str>,
    ) -> PackageSpec {
        PackageSpec {
            name: name.to_string(),
            version: ver,
            source_hash: [hash_byte; 32],
            deps: deps
                .into_iter()
                .map(|(n, v)| (n.to_string(), v))
                .collect(),
            declared_effects: effects.into_iter().map(str::to_string).collect(),
        }
    }

    #[test]
    fn mvs_picks_minimum_satisfying_version_and_blocks_unauthorized_net() {
        let reg = vec![
            pkg("json", SemVer::new(1, 1, 0), 1, vec![], vec![]),
            pkg("json", SemVer::new(1, 2, 0), 2, vec![], vec![]),
            pkg("evil", SemVer::new(1, 0, 0), 9, vec![], vec!["port Net"]),
        ];

        let allowed = BTreeSet::new();
        let res = resolve_mvs(&[("json".into(), SemVer::new(1, 1, 0))], &reg, &allowed).unwrap();
        assert_eq!(res["json"].version, SemVer::new(1, 1, 0));
        let d1 = compute_gfcas2_lock_digest(&res);
        assert_eq!(d1, compute_gfcas2_lock_digest(&res));

        // Supply-chain poisoning with undeclared port Net MUST be blocked
        let err = resolve_mvs(&[("evil".into(), SemVer::new(1, 0, 0))], &reg, &allowed);
        assert!(matches!(err, Err(PkgError::UnauthorizedEffect { .. })));
    }

    #[test]
    fn mvs_two_phase_prunes_orphaned_transitive_deps_from_upgraded_package() {
        // `app_a` requires `mid` 1.0.0, which pulls in `orphan` 1.0.0.
        // `app_b` requires `mid` 1.2.0, which drops `orphan`.
        // Phase 2 must select `mid` 1.2.0 and prune `orphan` completely.
        let reg = vec![
            pkg("app_a", SemVer::new(1, 0, 0), 1, vec![("mid", SemVer::new(1, 0, 0))], vec![]),
            pkg("app_b", SemVer::new(1, 0, 0), 2, vec![("mid", SemVer::new(1, 2, 0))], vec![]),
            pkg("mid", SemVer::new(1, 0, 0), 3, vec![("orphan", SemVer::new(1, 0, 0))], vec![]),
            pkg("mid", SemVer::new(1, 2, 0), 4, vec![], vec![]),
            pkg("orphan", SemVer::new(1, 0, 0), 5, vec![], vec!["port Net"]),
        ];

        let allowed = BTreeSet::new();
        let res = resolve_mvs(
            &[
                ("app_a".into(), SemVer::new(1, 0, 0)),
                ("app_b".into(), SemVer::new(1, 0, 0)),
            ],
            &reg,
            &allowed,
        )
        .unwrap();

        assert_eq!(res["mid"].version, SemVer::new(1, 2, 0));
        assert!(!res.contains_key("orphan"));
        assert_eq!(res.len(), 3);
    }

    #[test]
    fn mvs_handles_dependency_cycles_without_infinite_loop() {
        let reg = vec![
            pkg("a", SemVer::new(1, 0, 0), 1, vec![("b", SemVer::new(1, 0, 0))], vec![]),
            pkg("b", SemVer::new(1, 0, 0), 2, vec![("a", SemVer::new(1, 0, 0))], vec![]),
        ];

        let allowed = BTreeSet::new();
        let res = resolve_mvs(&[("a".into(), SemVer::new(1, 0, 0))], &reg, &allowed).unwrap();
        assert_eq!(res.len(), 2);
        assert_eq!(res["a"].version, SemVer::new(1, 0, 0));
        assert_eq!(res["b"].version, SemVer::new(1, 0, 0));
    }

    #[test]
    fn mvs_detects_major_version_diamond_conflict() {
        let reg = vec![
            pkg("p1", SemVer::new(1, 0, 0), 1, vec![("core", SemVer::new(1, 0, 0))], vec![]),
            pkg("p2", SemVer::new(1, 0, 0), 2, vec![("core", SemVer::new(2, 0, 0))], vec![]),
            pkg("core", SemVer::new(1, 0, 0), 3, vec![], vec![]),
            pkg("core", SemVer::new(2, 0, 0), 4, vec![], vec![]),
        ];

        let allowed = BTreeSet::new();
        let err = resolve_mvs(
            &[
                ("p1".into(), SemVer::new(1, 0, 0)),
                ("p2".into(), SemVer::new(1, 0, 0)),
            ],
            &reg,
            &allowed,
        );
        assert!(matches!(err, Err(PkgError::MajorVersionDiamondConflict { .. })));
    }

    #[test]
    fn lock_digest_changes_on_dep_or_effect_tampering_and_is_order_independent() {
        let base_pkg = pkg(
            "svc",
            SemVer::new(1, 0, 0),
            7,
            vec![("b", SemVer::new(1, 0, 0)), ("a", SemVer::new(1, 1, 0))],
            vec!["port Clock"],
        );
        let reordered_deps_pkg = pkg(
            "svc",
            SemVer::new(1, 0, 0),
            7,
            vec![("a", SemVer::new(1, 1, 0)), ("b", SemVer::new(1, 0, 0))],
            vec!["port Clock"],
        );
        let tampered_dep_pkg = pkg(
            "svc",
            SemVer::new(1, 0, 0),
            7,
            vec![("a", SemVer::new(1, 2, 0)), ("b", SemVer::new(1, 0, 0))],
            vec!["port Clock"],
        );
        let tampered_effect_pkg = pkg(
            "svc",
            SemVer::new(1, 0, 0),
            7,
            vec![("a", SemVer::new(1, 1, 0)), ("b", SemVer::new(1, 0, 0))],
            vec!["port Clock", "port Net"],
        );

        let d_base = compute_gfcas2_lock_digest(&BTreeMap::from([("svc".into(), base_pkg)]));
        let d_reordered =
            compute_gfcas2_lock_digest(&BTreeMap::from([("svc".into(), reordered_deps_pkg)]));
        let d_dep =
            compute_gfcas2_lock_digest(&BTreeMap::from([("svc".into(), tampered_dep_pkg)]));
        let d_eff =
            compute_gfcas2_lock_digest(&BTreeMap::from([("svc".into(), tampered_effect_pkg)]));

        assert_eq!(d_base, d_reordered);
        assert_ne!(d_base, d_dep);
        assert_ne!(d_base, d_eff);
    }
}
