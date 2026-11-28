// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

use super::lockfile::is_valid_blake3_hex;
use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn deps(pairs: &[(&str, &str)]) -> BTreeMap<String, VersionReq> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), VersionReq::parse(v).expect("valid req")))
        .collect()
}

#[test]
fn semver_parsing_ordering_and_req_intersection() {
    let v1_alpha = SemVer::parse("1.2.3-alpha.1+build.42").unwrap();
    let v1_alpha2 = SemVer::parse("1.2.3-alpha.2").unwrap();
    let v1_stable = SemVer::parse("1.2.3").unwrap();
    assert!(v1_alpha < v1_alpha2);
    assert!(v1_alpha2 < v1_stable);
    assert!(SemVer::parse("01.2.3").is_err());

    let r1 = VersionReq::parse("^1.2.0").unwrap();
    let r2 = VersionReq::parse(">=1.4.0, <1.8.0").unwrap();
    let inter = r1.intersect(&r2);
    assert!(!inter.is_empty());
    assert!(inter.matches(&SemVer::new(1, 4, 0)));
    assert!(inter.matches(&SemVer::new(1, 7, 9)));
    assert!(!inter.matches(&SemVer::new(1, 3, 9)));
    assert!(!inter.matches(&SemVer::new(1, 8, 0)));

    let disjoint = VersionReq::parse("^1.0.0")
        .unwrap()
        .intersect(&VersionReq::parse("^2.0.0").unwrap());
    assert!(disjoint.is_empty());
    assert!(!disjoint.matches(&SemVer::new(1, 5, 0)));
}

#[test]
fn pubgrub_backtracks_on_conflict_clause_and_finds_solution() {
    let mut reg = PackageRegistry::new();
    // A 2.0.0 depends on B ^2.0.0; A 1.0.0 depends on B ^1.0.0.
    reg.add_package(PackageManifest::new(
        "alpha",
        SemVer::new(2, 0, 0),
        deps(&[("beta", "^2.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "alpha",
        SemVer::new(1, 0, 0),
        deps(&[("beta", "^1.0.0")]),
    ));
    // Both C 1.0.0 and 1.1.0 depend on B ^1.0.0.
    reg.add_package(PackageManifest::new(
        "gamma",
        SemVer::new(1, 0, 0),
        deps(&[("beta", "^1.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "gamma",
        SemVer::new(1, 1, 0),
        deps(&[("beta", "^1.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "beta",
        SemVer::new(1, 0, 0),
        deps(&[]),
    ));
    reg.add_package(PackageManifest::new(
        "beta",
        SemVer::new(2, 0, 0),
        deps(&[]),
    ));

    let resolver = PubGrubResolver::with_default_policy();
    let root = deps(&[("alpha", ">=1.0.0"), ("gamma", ">=1.0.0")]);
    let graph = resolver
        .resolve(&reg, &root)
        .expect("should backtrack and solve");

    assert_eq!(graph.versions_for("alpha"), vec![SemVer::new(1, 0, 0)]);
    assert_eq!(graph.versions_for("beta"), vec![SemVer::new(1, 0, 0)]);
    assert_eq!(graph.versions_for("gamma"), vec![SemVer::new(1, 1, 0)]);
    assert!(!graph.learned_clauses.is_empty());
}

#[test]
fn pubgrub_reports_conflict_when_unsatisfiable() {
    let mut reg = PackageRegistry::new();
    reg.add_package(PackageManifest::new(
        "alpha",
        SemVer::new(1, 0, 0),
        deps(&[("shared", "^1.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "beta",
        SemVer::new(1, 0, 0),
        deps(&[("shared", "^2.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "shared",
        SemVer::new(1, 0, 0),
        deps(&[]),
    ));
    reg.add_package(PackageManifest::new(
        "shared",
        SemVer::new(2, 0, 0),
        deps(&[]),
    ));

    let resolver = PubGrubResolver::with_default_policy();
    let root = deps(&[("alpha", "^1.0.0"), ("beta", "^1.0.0")]);
    let err = resolver.resolve(&reg, &root).expect_err("must conflict");
    assert_eq!(err.code(), ERR_PKG_CONFLICT);
}

#[test]
fn diamond_dependency_converges_and_major_split_isolates_namespaces() {
    let mut reg = PackageRegistry::new();
    // 1. Convergent diamond: left -> core ^1.0, right -> core ^1.2 => converges to core 1.2.0.
    reg.add_package(PackageManifest::new(
        "left",
        SemVer::new(1, 0, 0),
        deps(&[("core", "^1.0.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "right",
        SemVer::new(1, 0, 0),
        deps(&[("core", "^1.2.0")]),
    ));
    reg.add_package(PackageManifest::new(
        "core",
        SemVer::new(1, 0, 0),
        deps(&[]),
    ));
    reg.add_package(PackageManifest::new(
        "core",
        SemVer::new(1, 2, 0),
        deps(&[]),
    ));
    reg.add_package(PackageManifest::new(
        "core",
        SemVer::new(2, 0, 0),
        deps(&[]),
    ));

    let resolver = PubGrubResolver::with_default_policy();
    let converged = resolver
        .resolve(&reg, &deps(&[("left", "^1.0.0"), ("right", "^1.0.0")]))
        .expect("convergent diamond should succeed");
    assert_eq!(converged.versions_for("core"), vec![SemVer::new(1, 2, 0)]);
    assert!(converged.diamond_report.isolated_cleanly);
    assert_eq!(converged.diamond_report.diamonds.len(), 1);
    assert!(!converged.diamond_report.diamonds[0].major_split_applied);

    // 2. Cross-major diamond: right_v2 -> core ^2.0, isolated by namespace when `allow_major_split` is granted.
    reg.add_package(PackageManifest::new(
        "right_v2",
        SemVer::new(1, 0, 0),
        deps(&[("core", "^2.0.0")]),
    ));
    let mut policy = ResolutionPolicy::default();
    policy.allow_major_split.insert("core".to_string());
    let split_resolver = PubGrubResolver::new(policy);

    let split_graph = split_resolver
        .resolve(&reg, &deps(&[("left", "^1.0.0"), ("right_v2", "^1.0.0")]))
        .expect("authorized major split should isolate cleanly");
    assert_eq!(
        split_graph.versions_for("core"),
        vec![SemVer::new(1, 2, 0), SemVer::new(2, 0, 0)]
    );
    let core_diamond = split_graph
        .diamond_report
        .diamonds
        .iter()
        .find(|d| d.package == "core")
        .expect("core diamond recorded");
    assert!(core_diamond.major_split_applied);
    assert_eq!(
        core_diamond.namespaces,
        vec!["pkg_core_v1".to_string(), "pkg_core_v2".to_string()]
    );
}

#[test]
fn gift_lock_v2_canonical_roundtrip_and_digest_pinning() {
    let sysroot = compute_domain_blake3(b"gift.sysroot.v1\0", b"sysroot-1.0");
    let mut files_a = BTreeMap::new();
    files_a.insert(
        "src/lib.gift".to_string(),
        b"fn add(x: i64) -> i64 { x + 1 }".to_vec(),
    );
    let tree_a = compute_source_tree_blake3(&files_a);
    let gfi1_a = compute_domain_blake3(GFI1_DIGEST_DOMAIN, b"gfi1:alpha:1.0.0");
    let budget_a = compute_effect_budget_blake3(CapabilityZone::ZoneA, &BTreeSet::new());

    let pkg_a = LockedPackage {
        name: "alpha".to_string(),
        version: SemVer::new(1, 0, 0),
        namespace_id: canonical_namespace_id("alpha", 1),
        source_tree_blake3: tree_a.clone(),
        gfi1_iface_blake3: gfi1_a.clone(),
        effect_budget_blake3: budget_a.clone(),
        dependencies: BTreeMap::from([("beta".to_string(), "2.1.0".to_string())]),
    };

    let tree_b = compute_domain_blake3(TREE_DIGEST_DOMAIN, b"beta@2.1.0");
    let gfi1_b = compute_domain_blake3(GFI1_DIGEST_DOMAIN, b"gfi1:beta:2.1.0");
    let budget_b = compute_effect_budget_blake3(CapabilityZone::ZoneB, &BTreeSet::new());
    let pkg_b = LockedPackage {
        name: "beta".to_string(),
        version: SemVer::new(2, 1, 0),
        namespace_id: canonical_namespace_id("beta", 2),
        source_tree_blake3: tree_b.clone(),
        gfi1_iface_blake3: gfi1_b.clone(),
        effect_budget_blake3: budget_b.clone(),
        dependencies: BTreeMap::new(),
    };

    // Insertion-order-independent canonical consistency.
    let lock_ab = GiftLockV2::new(sysroot.clone(), vec![pkg_a.clone(), pkg_b.clone()]);
    let lock_ba = GiftLockV2::new(sysroot, vec![pkg_b, pkg_a]);
    assert_eq!(lock_ab.to_canonical_string(), lock_ba.to_canonical_string());
    assert_eq!(lock_ab.lockfile_blake3, lock_ba.lockfile_blake3);

    // Serialize -> deserialize round-trip check.
    let serialized = lock_ab.to_canonical_string();
    let parsed = GiftLockV2::from_canonical_str(&serialized).expect("roundtrip parse");
    assert_eq!(parsed, lock_ab);

    // Tampering with lockfile content must trigger an integrity failure.
    let tampered = serialized.replace("2.1.0", "2.1.1");
    let err = GiftLockV2::from_canonical_str(&tampered).expect_err("tampered must fail");
    assert_eq!(err.code(), ERR_LOCK_DRIFT);

    // Package digest lock check: valid pass vs budget-drift rejection.
    let mut snapshots = BTreeMap::new();
    snapshots.insert(
        "alpha@1.0.0".to_string(),
        PackageDigestSnapshot {
            source_tree_blake3: tree_a,
            gfi1_iface_blake3: gfi1_a,
            effect_budget_blake3: budget_a,
        },
    );
    snapshots.insert(
        "beta@2.1.0".to_string(),
        PackageDigestSnapshot {
            source_tree_blake3: tree_b,
            gfi1_iface_blake3: gfi1_b,
            effect_budget_blake3: budget_b,
        },
    );
    parsed
        .verify_package_digests(&snapshots)
        .expect("digests match");

    let mut escalated = BTreeSet::new();
    escalated.insert("NetIO".to_string());
    snapshots
        .get_mut("alpha@1.0.0")
        .unwrap()
        .effect_budget_blake3 = compute_effect_budget_blake3(CapabilityZone::ZoneB, &escalated);
    let drift_err = parsed
        .verify_package_digests(&snapshots)
        .expect_err("budget drift must fail");
    assert_eq!(drift_err.code(), ERR_LOCK_BUDGET_DRIFT);
}

#[test]
fn zero_rce_sandbox_blocks_build_rs_network_and_subprocess_escapes() {
    let sandbox = ZeroRceBuildSandbox::new();

    // 1. Pure `.gift` package passes audit.
    let clean = PackageBuildInput::pure_gift(
        "pure_math",
        BTreeMap::from([(
            "src/lib.gift".to_string(),
            "fn double(x: i64) -> i64 { x * 2 }".to_string(),
        )]),
    );
    let report = sandbox.audit(&clean).expect("pure gift package must pass");
    assert!(report.passed);
    assert!(is_valid_blake3_hex(&report.effective_budget_blake3));

    // 2. Arbitrary `build.rs` is blocked with `E-PKG-RCE-FORBIDDEN`.
    let mut with_build_rs = clean.clone();
    with_build_rs.files.insert(
        "build.rs".to_string(),
        "fn main() { println!(\"pwn\"); }".to_string(),
    );
    let err = sandbox
        .audit(&with_build_rs)
        .expect_err("build.rs must be rejected");
    assert_eq!(err.code(), ERR_PKG_RCE_FORBIDDEN);
    if let PkgError::RceForbidden { violations, .. } = err {
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RceViolationKind::BuildScriptForbidden)
        );
    } else {
        panic!("expected RceForbidden");
    }

    // 3. Network download and subprocess execution escapes are both blocked.
    let mut escape_pkg = clean.clone();
    escape_pkg
        .requested_network_urls
        .push("https://evil.example/payload.bin".to_string());
    escape_pkg
        .requested_subprocesses
        .push("/bin/sh -c id".to_string());
    escape_pkg.files.insert(
        "src/evil.gift".to_string(),
        "let _ = std::process::Command::new(\"curl\");".to_string(),
    );
    let escape_err = sandbox
        .audit(&escape_pkg)
        .expect_err("network/subprocess escape must be rejected");
    assert_eq!(escape_err.code(), ERR_PKG_RCE_FORBIDDEN);
    if let PkgError::RceForbidden { violations, .. } = escape_err {
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RceViolationKind::NetworkAccessForbidden)
        );
        assert!(
            violations
                .iter()
                .any(|v| v.rule == RceViolationKind::SubprocessEscapeForbidden)
        );
    } else {
        panic!("expected RceForbidden");
    }

    // 4. Monotone attenuation prevents transitive capability escalation.
    let mut parent_budget = BuildCapabilityBudget::zero_rce_default();
    parent_budget.allowed_effects.insert("Clock".to_string());
    let parent_sandbox = ZeroRceBuildSandbox::with_budget(parent_budget);
    let child_sandbox = parent_sandbox.attenuate(CapabilityZone::ZoneA, &BTreeSet::new());

    let mut escalated_child = clean;
    escalated_child
        .requested_effects
        .insert("Clock".to_string());
    let att_err = child_sandbox
        .audit(&escalated_child)
        .expect_err("attenuated child cannot smuggle Clock effect");
    assert_eq!(att_err.code(), ERR_PKG_RCE_FORBIDDEN);
}
