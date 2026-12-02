// SPDX-License-Identifier: MPL-2.0
//! Red-Team Vector Manifest (`RT-49 .. RT-56`) mapped to `spec/machine/redteam_64_manifest.json`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave4RedTeamVector {
    pub id: &'static str,
    pub target_crate: &'static str,
    pub invariant: &'static str,
    pub test_fn: &'static str,
}

pub const WAVE4_REDTEAM_VECTORS: [Wave4RedTeamVector; 8] = [
    Wave4RedTeamVector {
        id: "RT-49",
        target_crate: "gift-codegen",
        invariant: "0-rustc 6-lane Direct-IR + R-02 NaN canonicalization + R-03 BoundsFault",
        test_fn: "rt_49_six_lane_zero_rustc_and_r02_nan_canonicalization",
    },
    Wave4RedTeamVector {
        id: "RT-50",
        target_crate: "gift-codegen",
        invariant: ".text.gift_ct downward closure & G-CT-1..G-CT-4 enforcement",
        test_fn: "rt_50_ct_downward_closure_blocks_indirect_port_and_secret_branches",
    },
    Wave4RedTeamVector {
        id: "RT-51",
        target_crate: "gift-codegen",
        invariant: "GFABI1 24B Outcome4 + ZERO-PAD-INVARIANT + 1B ZST sentinel",
        test_fn: "rt_51_gfabi1_24b_outcome4_zero_pad_and_zst_sentinel",
    },
    Wave4RedTeamVector {
        id: "RT-52",
        target_crate: "gift-codegen",
        invariant: "Native CET/BTI/RV64 + Wasm-Det atomic ban + SPIR-V magic/structure",
        test_fn: "rt_52_direct_native_wasm_and_spirv_emitters_enforce_hardening",
    },
    Wave4RedTeamVector {
        id: "RT-53",
        target_crate: "gift-runtime",
        invariant: "SecretArena quiesce barrier + SIGTERM coordinator zeroization",
        test_fn: "rt_53_secret_arena_quiesce_barrier_blocks_race_zero_during_sigterm",
    },
    Wave4RedTeamVector {
        id: "RT-54",
        target_crate: "gift-runtime",
        invariant: "GAP-P0-2 DetMap/DetRng bit-exact determinism",
        test_fn: "rt_54_det_collections_and_prng_eliminate_gap_p0_2_nondeterminism",
    },
    Wave4RedTeamVector {
        id: "RT-55",
        target_crate: "gift-runtime",
        invariant: "GFTREC01 flight-recorder deterministic replay parity",
        test_fn: "rt_55_gftrec01_flight_recorder_replay_detects_divergence",
    },
    Wave4RedTeamVector {
        id: "RT-56",
        target_crate: "gift-runtime",
        invariant: "58 std.* modules & fail-closed CapabilityGate",
        test_fn: "rt_56_58_std_modules_and_fail_closed_capability_gate",
    },
];
