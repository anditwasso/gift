// SPDX-License-Identifier: MPL-2.0
//! Wave 2 Red-Team Specification & Manifest Verification (`RT-17`..=`RT-40`).
//!
//! Directly mapped 1:1 to `spec/machine/redteam_64_manifest.json`
//! (Domains D3, D4, and D5) and `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`.
//!
//! Zero external crate dependencies: compiles standalone with
//! `rustc --edition 2024 --test tests/redteam/rt_wave2_spec.rs`
//! or as a standard Cargo integration test.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Structured Wave-2 Red-Team Vector Table (`RT-17`..=`RT-40`)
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

const WAVE2_REDTEAM_VECTORS: [RedTeamVector; 24] = [
    // ---- Domain D3: Types, Visibility, 5-Axis Lattice & 6 Execution Gates (RT-17..=RT-24) ----
    RedTeamVector {
        id: "RT-17",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "ZoneAEscapeToZoneBC",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:17",
        target_crate: "gift-typeck",
        attack_payload: "Zone A entry imports PtrInt / port Atomic / TestOnly or bypasses Zone C Untrusted<T> wrap",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-ZONE-BOUNDARY",
        expected_verdict: "Reject !ZoneA types/ports at Zone A entry and enforce Untrusted<T> on Zone C return",
    },
    RedTeamVector {
        id: "RT-18",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "EvidenceLaundering",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:18",
        target_crate: "gift-typeck",
        attack_payload: "Zone B/C runtime assertion or Untrusted<T> re-packaged as verified Zone A proof witness",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-VER-LAUNDER",
        expected_verdict: "Forbid laundering unverified Zone B/C values into trusted proof witnesses",
    },
    RedTeamVector {
        id: "RT-19",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "ExposeScopedCpsYield",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:19",
        target_crate: "gift-typeck",
        attack_payload: "Secret<T>::expose_scoped(|plain| { persist_yield(); }) crosses CPS suspension point",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-SEC-EXPOSE-CPS",
        expected_verdict: "Enforce Gate 3 Rank-2 !CPS on expose_scoped closure body and route to Direct CT",
    },
    RedTeamVector {
        id: "RT-20",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "PcSecretPersist",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:20",
        target_crate: "gift-typeck",
        attack_payload: "Branch on Secret<T> sets pc_secret=true then invokes GSP2 snapshot / GFTREC01 / network emit",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-SEC-PC-PERSIST",
        expected_verdict: "Enforce Gate 4 blocking persistence, flight recording, and external observation under pc_secret",
    },
    RedTeamVector {
        id: "RT-21",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "PureFrozenGenericLeak",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:21",
        target_crate: "gift-typeck",
        attack_payload: "Generic T by PureFrozen instantiated with Cell<I64>, Secret<Bytes>, Arena handle, or dynamic VWT bypass",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-PUREFROZEN-VIOLATION",
        expected_verdict: "Enforce 5th axis PureFrozen(T) = Send && !Linear && !Arena && !InteriorMut && !Finalizer",
    },
    RedTeamVector {
        id: "RT-22",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "CrossFilePrivateItem",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:22",
        target_crate: "gift-typeck",
        attack_payload: "Module B imports or references `_InternalHelper` or `_SecretType` declared in Module A",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-VIS-PRIVATE-ITEM",
        expected_verdict: "Reject cross-file access to single-underscore private(_) top-level items",
    },
    RedTeamVector {
        id: "RT-23",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "WhiteboxGfi2PrivRetest",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:23",
        target_crate: "gift-typeck",
        attack_payload: "White-box TestOnly recheck against GFI2-GUA + GFI2-PRIV digests after private body edit",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Preserve 0/1-hop Early Cutoff on GFI2-GUA while rechecking GFI2-PRIV white-box invariants",
    },
    RedTeamVector {
        id: "RT-24",
        domain: "D3",
        domain_name: "Types_Vis_5Axis_6Gates",
        name: "FacadeNonExportReject",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:24",
        target_crate: "gift-typeck",
        attack_payload: "lib.gift or workspace.gift facade contains value binding or re-exports a `_private` item",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-VIS-FACADE-NON-EXPORT",
        expected_verdict: "Enforce pure path-only re-exports in lib.gift / workspace.gift and forbid private(_) export",
    },
    // ---- Domain D4: MVS-2A, Linear Unwinding & Concurrency (RT-25..=RT-32) ----
    RedTeamVector {
        id: "RT-25",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "StackBoundExceeded",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:25",
        target_crate: "gift-mem",
        attack_payload: "Static call-graph frame sum exceeds configured Zone A / target stack ceiling",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-STACK-BOUND",
        expected_verdict: "Fail closed when static call-graph stack frame upper bound exceeds limit",
    },
    RedTeamVector {
        id: "RT-26",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "ZoneACowCloneDenied",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:26",
        target_crate: "gift-mem",
        attack_payload: "Mutating Shared_omega path under Zone A implicit `never: CowClone` / `within CowClone(0)`",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-PROMOTE-FORBIDDEN",
        expected_verdict: "Reject silent CowClone promotion on Shared_omega paths when never: CowClone is active",
    },
    RedTeamVector {
        id: "RT-27",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "NestedNonLifoFrozenView",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:27",
        target_crate: "gift-mem",
        attack_payload: "Overlapping non-LIFO FrozenView<T> scopes keep scoped_freeze_cnt > 0 until final loan ends",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Maintain saturating scoped_freeze_cnt > 0 across nested/non-LIFO FrozenView lifetimes",
    },
    RedTeamVector {
        id: "RT-28",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "ZstLinearAcrossGfabi1",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:28",
        target_crate: "gift-mem",
        attack_payload: "Exporting bare ZstLinear (q=1) capability token or transparent wrapper across GFABI1 FFI",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-ABI-LINEAR-ZST-FORBIDDEN",
        expected_verdict: "Enforce Late Erasure and forbid bare ZstLinear tokens from crossing GFABI1 boundary",
    },
    RedTeamVector {
        id: "RT-29",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "PlaceTriePartialMoveShell",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:29",
        target_crate: "gift-mem",
        attack_payload: "Move p.a out of Perceus struct, keep p.b live, destruct R(s,p) leaves LIFO then perceus_free_shell",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Drop only initialized surviving leaves in R(s,p) and reclaim shell without double-drop",
    },
    RedTeamVector {
        id: "RT-30",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "RcWord32BitSatGuard",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:30",
        target_crate: "gift-mem",
        attack_payload: "32-bit / Wasm-Det rc_word reaches I32::MAX or RC_ATOMIC_SAT_LIMIT (I32::MIN/2)",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Guard rc_word against signed wraparound via PureFrozen freeze or deterministic Outcome4::Halt",
    },
    RedTeamVector {
        id: "RT-31",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "LinearSplitStateStrict",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:31",
        target_crate: "gift-mem",
        attack_payload: "Branch consumes q=1 linear resource on then-arm only, joining to Place Trie (1,1) in Tier L-Strict",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-LINEAR-SPLIT-STATE",
        expected_verdict: "Reject (1,1) split initialization state for strict linear resources in Tier L-Strict / Zone A",
    },
    RedTeamVector {
        id: "RT-32",
        domain: "D4",
        domain_name: "MVS2A_Linear_Concurrency",
        name: "BorrowMoveWhileActive",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:32",
        target_crate: "gift-mem",
        attack_payload: "Move prefix path p while Brandner 64-loan NLL holds active loan on overlapping path q",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-MOVE-WHILE-BORROWED",
        expected_verdict: "Reject moving any path overlapping an active NLL loan",
    },
    // ---- Domain D5: Completion Async I/O, Fork-Join & Hot Upgrade (RT-33..=RT-40) ----
    RedTeamVector {
        id: "RT-33",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "BufLease1000EarlyCancel",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:33",
        target_crate: "gift-effect",
        attack_payload: "1,000 early-cancelled io_uring/IOCP BufLease<Submitted, N> flights parked in OrphanDmaTable",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Reclaim all 1,000 orphaned buffers only on terminal CQE with UAF=0, Leaks=0, Pin=0",
    },
    RedTeamVector {
        id: "RT-34",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "IoFlightInTierLStrict",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:34",
        target_crate: "gift-effect",
        attack_payload: "Holding an in-flight IoFlight<N> / BufLease<Submitted, N> inside a Tier L-Strict / NoUnwind block",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-DMA-TIER-VIOLATION",
        expected_verdict: "Reject in-flight DMA leases in Tier L-Strict; require Tier L-Adj effect row",
    },
    RedTeamVector {
        id: "RT-35",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "ForkJoinMixedOutcome4",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:35",
        target_crate: "gift-effect",
        attack_payload: "Fork-Join branches return mixed [Ok, Fail, Cancel, Halt] with linear payloads and suppressed errors",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Deterministically merge Halt>Cancel>Fail>Ok, pin suppressed ring<4>, clean Ok payloads in reverse",
    },
    RedTeamVector {
        id: "RT-36",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "ForkJoinUninterruptibleFfi",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:36",
        target_crate: "gift-effect",
        attack_payload: "Fork-Join branch invokes uninterruptible blocking Zone C FFI without cooperative safepoint",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-FORK-UNINTERRUPTIBLE-FFI",
        expected_verdict: "Forbid uninterruptible blocking FFI inside Fork-Join to prevent join deadlock on sibling Halt",
    },
    RedTeamVector {
        id: "RT-37",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "ZoneARawAtomicReject",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:37",
        target_crate: "gift-effect",
        attack_payload: "Zone A function uses raw atomic RMW / memory fence or non-fixed-tree parallel float reduction",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MEM-ATOMIC-ZONE",
        expected_verdict: "Reject raw atomics in Zone A and restrict Zone B port Atomic to Acquire/Release/AcqRel/SeqCst",
    },
    RedTeamVector {
        id: "RT-38",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "IdempotencyKeyCodeEpoch",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:38",
        target_crate: "gift-effect",
        attack_payload: "Hot-upgrade / PersistedCps IdempotencyKey mixes mutable code_epoch into deduplication hash",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-UPG-IDEMPOTENCY-EPOCH",
        expected_verdict: "Forbid mixing code_epoch into IdempotencyKey so cross-upgrade replay stays idempotent",
    },
    RedTeamVector {
        id: "RT-39",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "SigtermSecretArenaQuiesce",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:39",
        target_crate: "gift-effect",
        attack_payload: "SIGTERM triggers WAL fdatasync, SecretArena explicit zeroize, OrphanDma quiesce before _exit(0)",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Zeroize SecretArena before _exit(0) while preserving safe kernel DMA drain on SIGTERM",
    },
    RedTeamVector {
        id: "RT-40",
        domain: "D5",
        domain_name: "AsyncIO_ForkJoin_HotUpgrade",
        name: "WasmDetV1ColdDrain",
        milestone_gate: "S3",
        seed_dst: "GIFT:REDTEAM:V1:40",
        target_crate: "gift-effect",
        attack_payload: "Wasm-Det v1 cold-drain upgrade checkpoints PersistedCps frame and restores deterministically",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Drain in-flight frames to cold PersistedCps checkpoint and resume bit-deterministically",
    },
];

/// Returns the complete Wave-2 Red-Team specification table (`RT-17`..=`RT-40`).
#[must_use]
pub fn wave2_redteam_vectors() -> &'static [RedTeamVector] {
    &WAVE2_REDTEAM_VECTORS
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
// Manifest 1:1 Synchronization Verification (`RT-17`..=`RT-40`)
// ---------------------------------------------------------------------------

#[test]
fn wave2_vectors_sync_1_to_1_with_redteam_64_manifest() {
    let root = find_repo_root();
    let manifest = fs::read_to_string(root.join("spec/machine/redteam_64_manifest.json"))
        .expect("read redteam_64_manifest.json");
    let diags = fs::read_to_string(root.join("spec/machine/diagnostics_v1.json"))
        .expect("read diagnostics_v1.json");
    let vectors = wave2_redteam_vectors();
    assert_eq!(vectors.len(), 24, "Wave 2 must cover RT-17..=RT-40");

    let mut seen_ids = BTreeSet::new();
    for (idx, v) in vectors.iter().enumerate() {
        let num = idx + 17;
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
                ExpectedOracle::Pass,
                "{}: NONE error code in Wave 2 must use O-PASS",
                v.id
            );
        }
    }
}

#[test]
fn wave2_domain_and_gate_partition_is_exact() {
    let vectors = wave2_redteam_vectors();
    let d3: Vec<_> = vectors.iter().filter(|v| v.domain == "D3").collect();
    let d4: Vec<_> = vectors.iter().filter(|v| v.domain == "D4").collect();
    let d5: Vec<_> = vectors.iter().filter(|v| v.domain == "D5").collect();

    assert_eq!(d3.len(), 8, "Domain D3 must contain RT-17..=RT-24");
    assert_eq!(d4.len(), 8, "Domain D4 must contain RT-25..=RT-32");
    assert_eq!(d5.len(), 8, "Domain D5 must contain RT-33..=RT-40");

    assert!(d3.iter().all(|v| v.milestone_gate == "S2"));
    assert!(d4.iter().all(|v| v.milestone_gate == "S3"));
    assert!(d5.iter().all(|v| v.milestone_gate == "S3"));

    assert_eq!(d3[0].id, "RT-17");
    assert_eq!(d3[7].id, "RT-24");
    assert_eq!(d4[0].id, "RT-25");
    assert_eq!(d4[7].id, "RT-32");
    assert_eq!(d5[0].id, "RT-33");
    assert_eq!(d5[7].id, "RT-40");
}
