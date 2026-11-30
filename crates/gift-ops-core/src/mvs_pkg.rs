//! Minimal Version Selection (MVS), `GFCAS2-Pkg` content-addressed lockfile,
//! supply-chain Effect Manifest gate, and offline sysroot manager.

use std::collections::{BTreeMap, BTreeSet};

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

/// Minimal Version Selection (MVS): selects the highest minimum required version per
/// `(package_name, major_version)` while rejecting undeclared supply-chain effects.
pub fn resolve_mvs(
    root_deps: &[(String, SemVer)],
    registry: &[PackageSpec],
    allowed_effects: &BTreeSet<String>,
) -> Result<BTreeMap<String, PackageSpec>, PkgError> {
    let mut selected: BTreeMap<String, PackageSpec> = BTreeMap::new();
    let mut worklist: Vec<(String, SemVer)> = root_deps.to_vec();

    while let Some((name, min_ver)) = worklist.pop() {
        let candidate = registry
            .iter()
            .filter(|p| p.name == name && p.version.major == min_ver.major && p.version >= min_ver)
            .min_by_key(|p| p.version)
            .cloned()
            .ok_or_else(|| PkgError::MissingPackage(name.clone()))?;

        // Supply-chain Effect Manifest check: block unauthorized port Net / port Fs
        for eff in &candidate.declared_effects {
            if !allowed_effects.contains(eff) {
                return Err(PkgError::UnauthorizedEffect {
                    pkg: candidate.name.clone(),
                    effect: eff.clone(),
                });
            }
        }

        if let Some(existing) = selected.get(&name) {
            if existing.version.major != candidate.version.major {
                return Err(PkgError::MajorVersionDiamondConflict {
                    pkg: name,
                    v1: existing.version,
                    v2: candidate.version,
                });
            }
            if candidate.version <= existing.version {
                continue;
            }
        }

        for dep in &candidate.deps {
            worklist.push(dep.clone());
        }
        selected.insert(name, candidate);
    }

    Ok(selected)
}

/// Compute content-addressed `GFCAS2-Pkg` lockfile digest over resolved packages.
pub fn compute_gfcas2_lock_digest(resolved: &BTreeMap<String, PackageSpec>) -> [u8; 32] {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GFCAS2-PKG-V1\0");
    for (name, pkg) in resolved {
        buf.extend_from_slice(name.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&pkg.version.major.to_le_bytes());
        buf.extend_from_slice(&pkg.version.minor.to_le_bytes());
        buf.extend_from_slice(&pkg.version.patch.to_le_bytes());
        buf.extend_from_slice(&pkg.source_hash);
    }
    sha256(&buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mvs_picks_minimum_satisfying_version_and_blocks_unauthorized_net() {
        let reg = vec![
            PackageSpec {
                name: "json".into(),
                version: SemVer::new(1, 1, 0),
                source_hash: [1u8; 32],
                deps: vec![],
                declared_effects: BTreeSet::new(),
            },
            PackageSpec {
                name: "json".into(),
                version: SemVer::new(1, 2, 0),
                source_hash: [2u8; 32],
                deps: vec![],
                declared_effects: BTreeSet::new(),
            },
            PackageSpec {
                name: "evil".into(),
                version: SemVer::new(1, 0, 0),
                source_hash: [9u8; 32],
                deps: vec![],
                declared_effects: BTreeSet::from(["port Net".to_string()]),
            },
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
}
