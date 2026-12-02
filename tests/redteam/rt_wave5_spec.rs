// SPDX-License-Identifier: MPL-2.0
//! Red-Team Vector Manifest (`RT-57 .. RT-64`) completing 64/64 vectors.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave5RedTeamVector {
    pub id: &'static str,
    pub target_crate: &'static str,
    pub invariant: &'static str,
    pub test_fn: &'static str,
}

pub const WAVE5_REDTEAM_VECTORS: [Wave5RedTeamVector; 8] = [
    Wave5RedTeamVector {
        id: "RT-57",
        target_crate: "gift-lsp",
        invariant: "1M-LOC GFI2-GUA early-cutoff incremental re-index",
        test_fn: "rt_57_lsp_gfi2_gua_early_cutoff_scales_across_edits",
    },
    Wave5RedTeamVector {
        id: "RT-58",
        target_crate: "gift-lsp",
        invariant: "UTF-16 surrogate pair LSP position accuracy",
        test_fn: "rt_58_lsp_utf16_surrogate_pair_position_accuracy",
    },
    Wave5RedTeamVector {
        id: "RT-59",
        target_crate: "gift-lsp",
        invariant: "AI-Native MCP JSON-RPC bridge (4 tools)",
        test_fn: "rt_59_ai_native_mcp_json_rpc_bridge_exposes_all_four_tools",
    },
    Wave5RedTeamVector {
        id: "RT-60",
        target_crate: "gift-lsp",
        invariant: "9 self-hosted compiler/zone_*/*.gift files lex cleanly under 21-word spec",
        test_fn: "rt_60_nine_bootstrap_compiler_files_lex_clean_under_21word_spec",
    },
    Wave5RedTeamVector {
        id: "RT-61",
        target_crate: "gift-ops-core",
        invariant: "MVS blocks unauthorized port Net & major-version diamond conflicts",
        test_fn: "rt_61_mvs_blocks_supply_chain_effect_escalation_and_major_diamond",
    },
    Wave5RedTeamVector {
        id: "RT-62",
        target_crate: "gift-ops-core",
        invariant: "6-way Diverse Double-Compiling detects single divergent backend",
        test_fn: "rt_62_six_way_ddc_detects_single_backdoored_backend",
    },
    Wave5RedTeamVector {
        id: "RT-63",
        target_crate: "gift-ops-core",
        invariant: "GDPR PITR shred-tombstone replay blocks deleted subject resurrection",
        test_fn: "rt_63_gdpr_pitr_shred_tombstones_prevent_deleted_user_resurrection",
    },
    Wave5RedTeamVector {
        id: "RT-64",
        target_crate: "gift-ops-core",
        invariant: "L2.5 Lean 4 obligation extraction & GFCAS2-Pkg lock determinism",
        test_fn: "rt_64_l25_lean4_extraction_and_gfcas2_lock_determinism",
    },
];
