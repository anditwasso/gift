// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `sre_ops` (Merkle audit logs, SLO budgets, and operational runbook checks).

use super::*;

fn sample_resolved() -> BTreeMap<String, PackageSpec> {
    BTreeMap::from([
        (
            "http".to_string(),
            PackageSpec {
                name: "http".into(),
                version: SemVer::new(1, 2, 3),
                source_hash: [0xab; 32],
                deps: vec![("json".into(), SemVer::new(1, 0, 0))],
                declared_effects: BTreeSet::from(["port Clock".into(), "port Net".into()]),
            },
        ),
        (
            "json".to_string(),
            PackageSpec {
                name: "json".into(),
                version: SemVer::new(1, 0, 0),
                source_hash: [0xcd; 32],
                deps: vec![],
                declared_effects: BTreeSet::new(),
            },
        ),
    ])
}

#[test]
fn spdx_2_3_json_contains_hashes_purls_effects_and_edges() {
    let resolved = sample_resolved();
    let spdx = generate_spdx_json("demo-app", &resolved);
    for s in [
        "\"spdxVersion\": \"SPDX-2.3\"",
        "\"name\": \"demo-app\"",
        "pkg:gift/http@1.2.3",
        "pkg:gift/json@1.0.0",
        "\"gift:declared_effects\": [\"port Clock\", \"port Net\"]",
        "\"relationshipType\": \"DEPENDS_ON\"",
    ] {
        assert!(spdx.contains(s));
    }
    assert!(spdx.contains(&"ab".repeat(32)) && spdx.contains(&"cd".repeat(32)));
    assert_eq!(spdx, generate_spdx_json("demo-app", &resolved));
}

#[test]
fn cyclonedx_1_5_json_contains_hashes_purls_effects_and_dependencies() {
    let resolved = sample_resolved();
    let cdx = generate_cyclonedx_json("demo-app", &resolved);
    for s in [
        "\"bomFormat\": \"CycloneDX\"",
        "\"specVersion\": \"1.5\"",
        "\"purl\": \"pkg:gift/http@1.2.3\"",
        "\"purl\": \"pkg:gift/json@1.0.0\"",
        "\"alg\": \"SHA-256\"",
        "\"name\": \"gift:declared_effects\"",
        "\"value\": \"port Clock,port Net\"",
        "\"dependsOn\": [\"pkg:gift/json@1.0.0\"]",
    ] {
        assert!(cdx.contains(s));
    }
    assert!(cdx.contains(&"ab".repeat(32)));
    assert_eq!(cdx, generate_cyclonedx_json("demo-app", &resolved));
}

#[test]
fn sysroot_manifest_key_is_deterministic_and_sensitive_to_inputs() {
    let m1 = SysrootManifest::new("0.2.0", "x86_64-unknown-linux-gnu", 58);
    assert!(m1.verify_key());
    assert_eq!(
        m1.abi_key,
        compute_sysroot_key("0.2.0", "x86_64-unknown-linux-gnu", 58)
    );
    assert_ne!(
        m1.abi_key,
        compute_sysroot_key("0.2.0", "aarch64-unknown-linux-gnu", 58)
    );
    assert_ne!(
        m1.abi_key,
        compute_sysroot_key("0.2.0", "x86_64-unknown-linux-gnu", 59)
    );
}

#[test]
fn publish_receipt_binds_all_fields_and_gates_on_ddc() {
    let (lock, sbom) = (sha256(b"lock"), sha256(b"sbom"));
    let ok = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, true);
    let bad = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, false);
    assert!(ok.is_publishable() && !bad.is_publishable());
    assert_ne!(ok.receipt_digest, bad.receipt_digest);
}
