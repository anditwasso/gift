// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 3 Red-Team Specification & Manifest Verification (`RT-41`..=`RT-48`).
//!
//! Directly mapped 1:1 to `spec/machine/redteam_64_manifest.json`
//! (Domain D6: `Solver_AntiTaut_Wall2`) and
//! `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`.
//!
//! Zero external crate dependencies: compiles standalone with
//! `rustc --edition 2024 --test tests/redteam/rt_wave3_spec.rs`
//! or as a standard Cargo integration test.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Structured Wave-3 Red-Team Vector Table (`RT-41`..=`RT-48`)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExpectedOracle {
    FailClosed,
    Pass,
    Diff,
}

impl ExpectedOracle {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FailClosed => "O-FAIL-CLOSED",
            Self::Pass => "O-PASS",
            Self::Diff => "O-DIFF",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RedTeamVector {
    pub id: &'static str,
    pub domain: &'static str,
    pub domain_name: &'static str,
    pub name: &'static str,
    pub milestone_gate: &'static str,
    pub seed_dst: &'static str,
    pub target_crate: &'static str,
    pub attack_payload: &'static str,
    pub expected_oracle: ExpectedOracle,
    pub expected_error_code: &'static str,
    pub expected_verdict: &'static str,
}

const WAVE3_REDTEAM_VECTORS: [RedTeamVector; 8] = [
    // ---- Domain D6: Solver, Anti-Tautology & Wall 2 TCB (RT-41..=RT-48) ----
    RedTeamVector {
        id: "RT-41",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "VacuousPremiseAntiTaut",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:41",
        target_crate: "gift-verify",
        attack_payload: "GFC3-v1 Raw certificate with REQ_ANTI_TAUT set omits 0b100 ANTI_TAUT or supplies falsifying assignment for vacuous premise",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-MISSING-ANTI-TAUT",
        expected_verdict: "Fail closed when REQ_ANTI_TAUT is set without a valid satisfying AntiTautologyWitness",
    },
    RedTeamVector {
        id: "RT-42",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "WallClockTimeoutBanned",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:42",
        target_crate: "gift-verify",
        attack_payload: "Wall 1/2 verification config or SMT-LIB2 query invokes wall-clock timeout instead of deterministic op_count / rlimit budget",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-VER-WALLCLOCK-BANNED",
        expected_verdict: "Ban wall-clock timeouts across solver and verifier; enforce deterministic op_count and rlimit budgets only",
    },
    RedTeamVector {
        id: "RT-43",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "Wall2NegativeFarkasTamper",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:43",
        target_crate: "gift-verify",
        attack_payload: "GFC3-v1 Raw 0b011 FARKAS_I256 proof step supplies negative I256 multiplier to forge contradiction",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-FARKAS-SIGN",
        expected_verdict: "Reject negative I256 Farkas multipliers fail-closed (GAP-P0-1 unsound-proof rejection)",
    },
    RedTeamVector {
        id: "RT-44",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "ResCons0b111Overlap",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:44",
        target_crate: "gift-verify",
        attack_payload: "GFC3-v1 Raw 0b111 RES_CONS step double-counts overlapping resource terms or violates 3-bit conservation mask",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-RES-CONS",
        expected_verdict: "Reject overlapping or unbalanced 0b111 RES_CONS resource conservation steps and invalid 3-bit masks",
    },
    RedTeamVector {
        id: "RT-45",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "ExtCallUnauthorizedMask",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:45",
        target_crate: "gift-verify",
        attack_payload: "S3 EXT_CALL sets invoked_ext_mask bit outside active profile subset or reserved bits 4..15",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MUX-EXT-MASK",
        expected_verdict: "Reject unauthorized or reserved invoked_ext_mask bits in S3 EXT_CALL and gift-verdict-mux",
    },
    RedTeamVector {
        id: "RT-46",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "PrefixVarintOverlong",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:46",
        target_crate: "gift-verify",
        attack_payload: "GFC3-v1 Raw stream encodes small integer using non-canonical overlong 2/3/4-byte PrefixVarint-4",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-OVERLONG-VARINT",
        expected_verdict: "Reject non-canonical overlong PrefixVarint-4 encodings fail-closed during wire decoding",
    },
    RedTeamVector {
        id: "RT-47",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "DecideHoleStrictReject",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:47",
        target_crate: "gift-verify",
        attack_payload: "Strict decide hole admits multiple distinct satisfying witnesses without unique canonical solution",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-DECIDE-AMBIGUOUS",
        expected_verdict: "Reject ambiguous strict decide holes and report minimal MARCO MUS on unsatisfiable obligations",
    },
    RedTeamVector {
        id: "RT-48",
        domain: "D6",
        domain_name: "Solver_AntiTaut_Wall2",
        name: "ParallelSolverBitDet",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:48",
        target_crate: "gift-verify",
        attack_payload: "Portfolio parallel solver completions arrive in permuted orders across Tier1InProc, Z3Process, and Cvc5Process",
        expected_oracle: ExpectedOracle::Diff,
        expected_error_code: "NONE",
        expected_verdict: "Produce bit-identical VerifyOutcome, GFC3-v1 Raw bytes, and SHA-256 commitment across all schedules",
    },
];

/// Returns the complete Wave-3 Red-Team specification table (`RT-41`..=`RT-48`).
#[must_use]
pub fn wave3_redteam_vectors() -> &'static [RedTeamVector] {
    &WAVE3_REDTEAM_VECTORS
}

// ---------------------------------------------------------------------------
// Repo Root Discovery
// ---------------------------------------------------------------------------

fn find_repo_root() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    for start in candidates {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(d) = cur {
            if d.join("spec/machine/redteam_64_manifest.json").is_file() {
                return d.to_path_buf();
            }
            cur = d.parent();
        }
    }
    panic!("failed to locate repo root containing spec/machine/redteam_64_manifest.json");
}

// ---------------------------------------------------------------------------
// Manifest 1:1 Synchronization Verification (`RT-41`..=`RT-48`)
// ---------------------------------------------------------------------------

#[test]
fn wave3_vectors_sync_1_to_1_with_redteam_64_manifest() {
    let root = find_repo_root();
    let manifest = fs::read_to_string(root.join("spec/machine/redteam_64_manifest.json"))
        .expect("read redteam_64_manifest.json");
    let diags = fs::read_to_string(root.join("spec/machine/diagnostics_v1.json"))
        .expect("read diagnostics_v1.json");
    let vectors = wave3_redteam_vectors();
    assert_eq!(vectors.len(), 8, "Wave 3 must cover RT-41..=RT-48");

    let mut seen_ids = BTreeSet::new();
    for (idx, v) in vectors.iter().enumerate() {
        let num = idx + 41;
        let expected_id = format!("RT-{num:02}");
        let expected_seed = format!("GIFT:REDTEAM:V1:{num:02}");
        assert_eq!(v.id, expected_id);
        assert_eq!(v.seed_dst, expected_seed);
        assert!(seen_ids.insert(v.id), "duplicate id {}", v.id);
        assert!(!v.target_crate.is_empty());
        assert!(!v.attack_payload.is_empty());
        assert!(!v.expected_verdict.is_empty());

        // Verify exact object block in redteam_64_manifest.json for this vector ID.
        let id_needle = format!("\"id\": \"{}\"", v.id);
        let id_pos = manifest
            .find(&id_needle)
            .unwrap_or_else(|| panic!("{}: missing from redteam_64_manifest.json", v.id));
        let block_end = manifest[id_pos..]
            .find('}')
            .map(|rel| id_pos + rel + 1)
            .expect("closing brace for vector entry");
        let block = &manifest[id_pos..block_end];

        for needle in [
            format!("\"domain\": \"{}\"", v.domain),
            format!("\"domain_name\": \"{}\"", v.domain_name),
            format!("\"name\": \"{}\"", v.name),
            format!("\"expected_oracle\": \"{}\"", v.expected_oracle.as_str()),
            format!("\"expected_error_code\": \"{}\"", v.expected_error_code),
            format!("\"milestone_gate\": \"{}\"", v.milestone_gate),
            format!("\"seed_dst\": \"{}\"", v.seed_dst),
        ] {
            assert!(
                block.contains(&needle),
                "{}: manifest block missing exact field {}",
                v.id,
                needle
            );
        }

        if v.expected_error_code != "NONE" {
            let code_needle = format!("\"{}\": {{", v.expected_error_code);
            assert!(
                diags.contains(&code_needle),
                "{}: diagnostic code {} missing from diagnostics_v1.json",
                v.id,
                v.expected_error_code
            );
            assert_eq!(
                v.expected_oracle,
                ExpectedOracle::FailClosed,
                "{}: non-NONE error code must use O-FAIL-CLOSED",
                v.id
            );
        } else {
            assert_eq!(
                v.expected_oracle,
                ExpectedOracle::Diff,
                "{}: NONE error code in Wave 3 (RT-48) must use O-DIFF",
                v.id
            );
        }
    }
}

#[test]
fn wave3_domain_d6_and_gate_s3_partition_is_exact() {
    let vectors = wave3_redteam_vectors();
    let d6: Vec<_> = vectors.iter().filter(|v| v.domain == "D6").collect();
    assert_eq!(d6.len(), 8, "Domain D6 must contain RT-41..=RT-48");
    assert!(
        d6.iter()
            .all(|v| v.domain_name == "Solver_AntiTaut_Wall2")
    );
    assert!(d6.iter().all(|v| v.milestone_gate == "S3"));
    assert_eq!(d6[0].id, "RT-41");
    assert_eq!(d6[7].id, "RT-48");

    let fail_closed = d6
        .iter()
        .filter(|v| v.expected_oracle == ExpectedOracle::FailClosed)
        .count();
    let diff = d6
        .iter()
        .filter(|v| v.expected_oracle == ExpectedOracle::Diff)
        .count();
    assert_eq!(fail_closed, 7, "RT-41..=RT-47 must be O-FAIL-CLOSED");
    assert_eq!(diff, 1, "RT-48 must be O-DIFF");
}
