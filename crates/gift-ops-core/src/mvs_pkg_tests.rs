// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `mvs_pkg` (minimal version selection, manifest parsing, and lockfile verification).

use super::*;

const fn v(major: u32, minor: u32, patch: u32) -> SemVer {
    SemVer::new(major, minor, patch)
}
fn pkg(
    name: &str,
    version: SemVer,
    hash: u8,
    deps: &[(&str, SemVer)],
    effs: &[&str],
) -> PackageSpec {
    PackageSpec {
        name: name.into(),
        version,
        source_hash: [hash; 32],
        deps: deps.iter().map(|(n, ver)| ((*n).into(), *ver)).collect(),
        declared_effects: effs.iter().map(|e| (*e).into()).collect(),
    }
}
fn roots(items: &[(&str, SemVer)]) -> Vec<(String, SemVer)> {
    items.iter().map(|(n, ver)| ((*n).into(), *ver)).collect()
}

#[test]
fn mvs_picks_minimum_satisfying_version_and_blocks_unauthorized_net() {
    let reg = [
        pkg("json", v(1, 1, 0), 1, &[], &[]),
        pkg("json", v(1, 2, 0), 2, &[], &[]),
        pkg("evil", v(1, 0, 0), 9, &[], &["port Net"]),
    ];
    let allowed = BTreeSet::new();
    let res = resolve_mvs(&roots(&[("json", v(1, 1, 0))]), &reg, &allowed).unwrap();
    assert_eq!(res["json"].version, v(1, 1, 0));
    let d1 = compute_gfcas2_lock_digest(&res);
    assert_eq!(d1, compute_gfcas2_lock_digest(&res));
    assert!(matches!(
        resolve_mvs(&roots(&[("evil", v(1, 0, 0))]), &reg, &allowed),
        Err(PkgError::UnauthorizedEffect { .. })
    ));
}

#[test]
fn mvs_two_phase_prunes_orphaned_transitive_deps_from_upgraded_package() {
    let reg = [
        pkg("app_a", v(1, 0, 0), 1, &[("mid", v(1, 0, 0))], &[]),
        pkg("app_b", v(1, 0, 0), 2, &[("mid", v(1, 2, 0))], &[]),
        pkg("mid", v(1, 0, 0), 3, &[("orphan", v(1, 0, 0))], &[]),
        pkg("mid", v(1, 2, 0), 4, &[], &[]),
        pkg("orphan", v(1, 0, 0), 5, &[], &["port Net"]),
    ];
    let res = resolve_mvs(
        &roots(&[("app_a", v(1, 0, 0)), ("app_b", v(1, 0, 0))]),
        &reg,
        &BTreeSet::new(),
    )
    .unwrap();
    assert_eq!(res["mid"].version, v(1, 2, 0));
    assert!(!res.contains_key("orphan"));
    assert_eq!(res.len(), 3);
}

#[test]
fn mvs_handles_dependency_cycles_without_infinite_loop() {
    let reg = [
        pkg("a", v(1, 0, 0), 1, &[("b", v(1, 0, 0))], &[]),
        pkg("b", v(1, 0, 0), 2, &[("a", v(1, 0, 0))], &[]),
    ];
    let res = resolve_mvs(&roots(&[("a", v(1, 0, 0))]), &reg, &BTreeSet::new()).unwrap();
    assert_eq!(
        (res.len(), res["a"].version, res["b"].version),
        (2, v(1, 0, 0), v(1, 0, 0))
    );
}

#[test]
fn mvs_detects_major_version_diamond_conflict() {
    let reg = [
        pkg("p1", v(1, 0, 0), 1, &[("core", v(1, 0, 0))], &[]),
        pkg("p2", v(1, 0, 0), 2, &[("core", v(2, 0, 0))], &[]),
        pkg("core", v(1, 0, 0), 3, &[], &[]),
        pkg("core", v(2, 0, 0), 4, &[], &[]),
    ];
    let err = resolve_mvs(
        &roots(&[("p1", v(1, 0, 0)), ("p2", v(1, 0, 0))]),
        &reg,
        &BTreeSet::new(),
    );
    assert!(matches!(
        err,
        Err(PkgError::MajorVersionDiamondConflict { .. })
    ));
}

#[test]
fn lock_digest_changes_on_dep_or_effect_tampering_and_is_order_independent() {
    let digest = |deps: &[(&str, SemVer)], effs: &[&str]| {
        compute_gfcas2_lock_digest(&BTreeMap::from([(
            "svc".into(),
            pkg("svc", v(1, 0, 0), 7, deps, effs),
        )]))
    };
    let d_base = digest(&[("b", v(1, 0, 0)), ("a", v(1, 1, 0))], &["port Clock"]);
    assert_eq!(
        d_base,
        digest(&[("a", v(1, 1, 0)), ("b", v(1, 0, 0))], &["port Clock"])
    );
    assert_ne!(
        d_base,
        digest(&[("a", v(1, 2, 0)), ("b", v(1, 0, 0))], &["port Clock"])
    );
    assert_ne!(
        d_base,
        digest(
            &[("a", v(1, 1, 0)), ("b", v(1, 0, 0))],
            &["port Clock", "port Net"]
        )
    );
}

#[cfg(feature = "industrial-ops")]
#[test]
fn gift_toml_manifest_roundtrip_with_package_and_dependencies() {
    let raw = r#"
[package]
name = "ledger-svc"
version = "1.0.0"
edition = "2026"
declared_effects = ["port Clock", "port Db"]

[dependencies]
gift-json = "1.2.0"
gift-std = "1.0.0"
"#;
    let parsed = parse_gift_toml(raw).unwrap();
    assert_eq!(parsed.package.name, "ledger-svc");
    assert_eq!(parsed.package.version, "1.0.0");
    assert_eq!(parsed.package.edition.as_deref(), Some("2026"));
    assert!(
        parsed
            .package
            .declared_effects
            .contains(&String::from("port Clock"))
    );
    assert!(
        parsed
            .package
            .declared_effects
            .contains(&String::from("port Db"))
    );
    assert_eq!(
        parsed.dependencies.get("gift-json").map(String::as_str),
        Some("1.2.0")
    );
    assert_eq!(
        parsed.dependencies.get("gift-std").map(String::as_str),
        Some("1.0.0")
    );

    let serialized = serialize_gift_toml(&parsed).unwrap();
    assert!(serialized.contains("[package]"));
    assert!(serialized.contains("[dependencies]"));

    let reparsed = parse_gift_toml(&serialized).unwrap();
    assert_eq!(reparsed, parsed);
}

#[cfg(feature = "industrial-ops")]
#[test]
fn gift_toml_manifest_defaults_optional_fields_and_rejects_malformed() {
    let minimal = r#"
[package]
name = "pure-math"
version = "0.1.0"
"#;
    let parsed = parse_gift_toml(minimal).unwrap();
    assert_eq!(parsed.package.name, "pure-math");
    assert_eq!(parsed.package.version, "0.1.0");
    assert!(parsed.package.edition.is_none());
    assert!(parsed.package.declared_effects.is_empty());
    assert!(parsed.dependencies.is_empty());

    let serialized = serialize_gift_toml(&parsed).unwrap();
    assert_eq!(parse_gift_toml(&serialized).unwrap(), parsed);

    assert!(parse_gift_toml("[package\nname = \"broken\"").is_err());
    assert!(parse_gift_toml("[dependencies]\ngift-std = \"1.0.0\"\n").is_err());
}
