// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ddc_audit` (diverse double-compiling verification and Lean 4 audit proofs).

use super::*;
use DdcPath::*;

const ALL_PATHS: [DdcPath; 6] = [
    CraneliftDev,
    LlvmRelease,
    WasmDet,
    Rv64Native,
    A64Native,
    ReferenceVm,
];

fn make_obs(paths: &[DdcPath], d: [u8; 32]) -> Vec<DdcObservation> {
    paths
        .iter()
        .map(|&path| DdcObservation {
            path,
            output_digest: d,
        })
        .collect()
}

#[test]
fn six_way_ddc_passes_on_agreement_and_catches_single_lane_divergence() {
    let d = sha256(b"canonical-output");
    let mut obs = make_obs(&ALL_PATHS, d);
    assert_eq!(
        verify_six_way_ddc(&obs),
        DdcVerdict::BitExactAgreement {
            digest: d,
            paths: 6
        }
    );
    obs[4].output_digest = sha256(b"trojan-output");
    assert!(matches!(
        verify_six_way_ddc(&obs),
        DdcVerdict::Divergence {
            divergent_path: A64Native,
            ..
        }
    ));
}

#[test]
fn six_way_ddc_rejects_duplicate_and_insufficient_lanes() {
    let d = sha256(b"canonical-output");
    let dup = make_obs(
        &[
            CraneliftDev,
            CraneliftDev,
            WasmDet,
            Rv64Native,
            A64Native,
            ReferenceVm,
        ],
        d,
    );
    assert_eq!(
        verify_six_way_ddc(&dup),
        DdcVerdict::DuplicatePath(CraneliftDev)
    );
    assert_eq!(
        verify_six_way_ddc(&make_obs(&ALL_PATHS[..3], d)),
        DdcVerdict::InsufficientPaths(3)
    );
}

#[test]
fn pitr_shred_tombstones_block_gdpr_resurrection() {
    let restored = BTreeSet::from(["u1".into(), "u2".into()]);
    let tombstones = BTreeSet::from(["u2".into()]);
    assert_eq!(
        verify_pitr_shred_tombstones(&restored, &tombstones),
        Err(vec!["u2".into()])
    );
}

#[test]
fn lean4_obligation_emits_hash_equality_not_vacuous_true() {
    let lean = extract_l25_lean4_obligation("Ledger", "conservation", "sum(in) == sum(out)");
    assert!(lean.contains("namespace Gift.L25.Ledger"));
    assert!(lean.contains("theorem conservation"));
    assert!(lean.contains("stage1_hash = stage2_hash"));
    assert!(!lean.contains(":= True"));
}
