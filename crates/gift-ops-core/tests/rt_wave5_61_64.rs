// SPDX-License-Identifier: MPL-2.0
//! Red-Team Integration Tests: RT-61 .. RT-64 (MVS Supply-Chain, 6-Way DDC, PITR, T0).

use std::collections::BTreeSet;

use gift_ir::hash::sha256;
use gift_ops_core::{
    DdcObservation, DdcPath, DdcVerdict, PackageSpec, PkgError, SemVer, compute_gfcas2_lock_digest,
    extract_l25_lean4_obligation, resolve_mvs, verify_pitr_shred_tombstones, verify_six_way_ddc,
};

#[test]
fn rt_61_mvs_blocks_supply_chain_effect_escalation_and_major_diamond() {
    let reg = vec![
        PackageSpec {
            name: "http_helper".into(),
            version: SemVer::new(1, 0, 0),
            source_hash: sha256(b"v1"),
            deps: vec![],
            declared_effects: BTreeSet::from(["port Net".to_string()]),
        },
        PackageSpec {
            name: "core_lib".into(),
            version: SemVer::new(1, 0, 0),
            source_hash: sha256(b"core1"),
            deps: vec![],
            declared_effects: BTreeSet::new(),
        },
        PackageSpec {
            name: "core_lib".into(),
            version: SemVer::new(2, 0, 0),
            source_hash: sha256(b"core2"),
            deps: vec![],
            declared_effects: BTreeSet::new(),
        },
    ];
    let no_effects = BTreeSet::new();
    let err = resolve_mvs(
        &[("http_helper".into(), SemVer::new(1, 0, 0))],
        &reg,
        &no_effects,
    );
    assert!(matches!(err, Err(PkgError::UnauthorizedEffect { .. })));

    let diamond = resolve_mvs(
        &[
            ("core_lib".into(), SemVer::new(1, 0, 0)),
            ("core_lib".into(), SemVer::new(2, 0, 0)),
        ],
        &reg,
        &no_effects,
    );
    assert!(matches!(
        diamond,
        Err(PkgError::MajorVersionDiamondConflict { .. })
    ));
}

#[test]
fn rt_62_six_way_ddc_detects_single_backdoored_backend() {
    let good = sha256(b"verified-artifact-v1");
    let mut obs = vec![
        DdcObservation {
            path: DdcPath::CraneliftDev,
            output_digest: good,
        },
        DdcObservation {
            path: DdcPath::LlvmRelease,
            output_digest: good,
        },
        DdcObservation {
            path: DdcPath::WasmDet,
            output_digest: good,
        },
        DdcObservation {
            path: DdcPath::Rv64Native,
            output_digest: good,
        },
        DdcObservation {
            path: DdcPath::A64Native,
            output_digest: good,
        },
        DdcObservation {
            path: DdcPath::ReferenceVm,
            output_digest: good,
        },
    ];
    assert_eq!(
        verify_six_way_ddc(&obs),
        DdcVerdict::BitExactAgreement {
            digest: good,
            paths: 6
        }
    );
    obs[2].output_digest = sha256(b"backdoored-wasm");
    assert!(matches!(
        verify_six_way_ddc(&obs),
        DdcVerdict::Divergence {
            divergent_path: DdcPath::WasmDet,
            ..
        }
    ));
}

#[test]
fn rt_63_gdpr_pitr_shred_tombstones_prevent_deleted_user_resurrection() {
    let restored = BTreeSet::from(["acct_1".into(), "acct_2".into(), "acct_3".into()]);
    let tombstones = BTreeSet::from(["acct_2".into()]);
    let err = verify_pitr_shred_tombstones(&restored, &tombstones).unwrap_err();
    assert_eq!(err, vec!["acct_2".to_string()]);

    let clean = BTreeSet::from(["acct_1".into(), "acct_3".into()]);
    assert!(verify_pitr_shred_tombstones(&clean, &tombstones).is_ok());
}

#[test]
fn rt_64_l25_lean4_extraction_and_gfcas2_lock_determinism() {
    let lean = extract_l25_lean4_obligation("Ledger", "conservation", "sum(in) == sum(out)");
    assert!(lean.contains("namespace Gift.L25.Ledger"));
    assert!(lean.contains("theorem conservation"));

    let reg = vec![PackageSpec {
        name: "std_core".into(),
        version: SemVer::new(1, 0, 0),
        source_hash: sha256(b"std_core"),
        deps: vec![],
        declared_effects: BTreeSet::new(),
    }];
    let resolved = resolve_mvs(
        &[("std_core".into(), SemVer::new(1, 0, 0))],
        &reg,
        &BTreeSet::new(),
    )
    .unwrap();
    let h1 = compute_gfcas2_lock_digest(&resolved);
    let h2 = compute_gfcas2_lock_digest(&resolved);
    assert_eq!(h1, h2);
}
