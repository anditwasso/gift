// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pgo_bolt_layout`.

use super::*;

fn mk_profile(
    sizes: &[(u64, usize)],
    calls: &[((u64, u64), u64)],
    edges: &[((u64, u32, u32), u64)],
) -> ProfileData {
    ProfileData {
        fn_sizes: sizes.iter().copied().collect(),
        call_counts: calls.iter().copied().collect(),
        edge_counts: edges.iter().copied().collect(),
    }
}

fn bb(
    fn_id: u64,
    block_id: u32,
    kind: BlockKind,
    size_bytes: usize,
    exec_count: u64,
    is_entry: bool,
) -> BasicBlockProfile {
    BasicBlockProfile {
        fn_id,
        block_id,
        kind,
        size_bytes,
        exec_count,
        is_entry,
    }
}

#[test]
fn test_profile_format_and_parse_roundtrip() {
    let profile = mk_profile(
        &[(1, 512), (2, 1024), (9, 256)],
        &[((1, 2), 50_000), ((2, 9), 12_500)],
        &[((1, 0, 1), 50_000), ((1, 0, 2), 0)],
    );
    let formatted = format_pgo_profile(&profile);
    assert!(formatted.starts_with(PGO_PROFILE_HEADER));
    let parsed = parse_pgo_profile(&formatted).expect("valid formatted profile must parse");
    assert_eq!(parsed, profile);
    assert_eq!(format_pgo_profile(&parsed), formatted);
}

#[test]
fn test_profile_parse_comments_and_rejects_bad_header() {
    let text = "# Stage-1 PGO + Stage-2 BOLT merged profile\nGIFT_PGO_BOLT_V1\n\n# Function sizes\nFN 10 256\nFN 20 512\nCALL 10 20 400\nCALL 10 20 600\nEDGE 10 0 1 1000\n";
    let parsed = parse_pgo_profile(text).expect("valid profile with comments must parse");
    assert_eq!(
        (parsed.fn_sizes.get(&10), parsed.fn_sizes.get(&20)),
        (Some(&256), Some(&512))
    );
    assert_eq!(
        (
            parsed.call_counts.get(&(10, 20)),
            parsed.edge_counts.get(&(10, 0, 1))
        ),
        (Some(&1000), Some(&1000))
    );
    assert_eq!(
        parse_pgo_profile("WRONG_HEADER\nFN 1 64\n")
            .expect_err("invalid header must return error")
            .line,
        1
    );
}

#[test]
fn test_profile_merge_two_stage() {
    let mut s1 = mk_profile(&[(1, 300)], &[], &[((1, 0, 1), 1000)]);
    s1.merge(&mk_profile(
        &[(1, 320), (2, 640)],
        &[((1, 2), 900)],
        &[((1, 0, 1), 500)],
    ));
    assert_eq!(
        (s1.fn_sizes.get(&1), s1.fn_sizes.get(&2)),
        (Some(&320), Some(&640))
    );
    assert_eq!(
        (s1.call_counts.get(&(1, 2)), s1.edge_counts.get(&(1, 0, 1))),
        (Some(&900), Some(&1500))
    );
}

#[test]
fn test_c3_hot_chain_clustering_sinks_cold_handlers_and_improves_ext_tsp() {
    let profile = mk_profile(
        &[
            (10, 512),
            (20, 16_384),
            (30, 16_384),
            (40, 16_384),
            (50, 512),
            (60, 16_384),
            (70, 16_384),
            (80, 16_384),
            (90, 512),
        ],
        &[((10, 50), 100_000), ((50, 90), 80_000)],
        &[],
    );
    let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);
    assert_eq!(plan.hot_order, vec![10, 50, 90]);
    assert_eq!(plan.hot_clusters, vec![vec![10, 50, 90]]);
    assert_eq!(plan.cold_order, vec![20, 30, 40, 60, 70, 80]);
    for p in &plan.placements {
        let (sec, name) = if plan.hot_order.contains(&p.fn_id) {
            (TextSection::TextHot, ".text")
        } else {
            (TextSection::TextUnlikely, ".text.unlikely")
        };
        assert_eq!((p.section, p.section.section_name()), (sec, name));
    }
    assert!(
        plan.after_score > plan.before_score
            && plan.score_delta > 0.0
            && (plan.after_score - 180_000.0).abs() < 1e-6
    );
}

#[test]
fn test_c3_respects_max_cluster_bytes_cap() {
    let profile = mk_profile(
        &[(1, 16_384), (2, 16_384), (3, 16_384)],
        &[((1, 2), 10_000), ((2, 3), 5_000)],
        &[],
    );
    let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);
    assert_eq!(plan.hot_clusters, vec![vec![1, 2], vec![3]]);
    assert_eq!(plan.hot_order, vec![1, 2, 3]);
    assert!(plan.cold_order.is_empty());
}

#[test]
fn test_c3_backward_hot_call_becomes_forward_adjacent() {
    let profile = mk_profile(
        &[(1, 256), (50, 32_768), (100, 256)],
        &[((100, 1), 20_000)],
        &[],
    );
    let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);
    assert_eq!((plan.hot_order, plan.cold_order), (vec![100, 1], vec![50]));
    assert!(plan.after_score > plan.before_score && (plan.after_score - 20_000.0).abs() < 1e-6);
}

#[test]
fn test_cold_outlining_identifies_zero_count_trap_and_error_blocks() {
    let blocks = [
        bb(7, 0, BlockKind::Normal, 96, 10_000, true),
        bb(7, 1, BlockKind::Normal, 128, 10_000, false),
        bb(7, 2, BlockKind::Normal, 64, 9_999, false),
        bb(7, 3, BlockKind::ErrorFormat, 256, 0, false),
        bb(7, 4, BlockKind::Trap, 64, 1, false),
        bb(7, 5, BlockKind::Unreachable, 32, 0, false),
        bb(7, 6, BlockKind::Normal, 128, 0, false),
    ];
    let plan = plan_cold_outlining(&blocks);
    assert_eq!(
        (plan.hot_blocks, plan.cold_section_blocks),
        (vec![0, 1, 2], vec![3, 4, 5, 6])
    );
    assert_eq!(plan.estimated_icache_savings_bytes, 256 + 64 + 32 + 128);
}

#[test]
fn test_cold_outlining_with_profile_edge_counts() {
    let profile = mk_profile(
        &[],
        &[],
        &[((42, 0, 1), 5_000), ((42, 1, 2), 5_000), ((42, 1, 3), 0)],
    );
    let blocks = [
        bb(42, 0, BlockKind::Normal, 64, 0, true),
        bb(42, 1, BlockKind::Normal, 128, 0, false),
        bb(42, 2, BlockKind::Normal, 64, 0, false),
        bb(42, 3, BlockKind::Trap, 192, 0, false),
    ];
    let plan = plan_cold_outlining_with_profile(42, &blocks, &profile);
    assert_eq!(
        (
            plan.hot_blocks,
            plan.cold_section_blocks,
            plan.estimated_icache_savings_bytes
        ),
        (vec![0, 1, 2], vec![3], 192)
    );
}

#[test]
fn test_c3_empty_and_all_cold_profiles() {
    let empty = plan_c3_function_layout(&ProfileData::new(), DEFAULT_MAX_CLUSTER_BYTES);
    assert!(
        empty.hot_order.is_empty() && empty.cold_order.is_empty() && empty.placements.is_empty()
    );
    assert!(empty.before_score.abs() < 1e-9 && empty.after_score.abs() < 1e-9);

    let cold = plan_c3_function_layout(
        &mk_profile(&[(5, 128), (2, 256)], &[], &[]),
        DEFAULT_MAX_CLUSTER_BYTES,
    );
    assert!(
        cold.hot_order.is_empty() && cold.cold_order == vec![2, 5] && cold.placements.len() == 2
    );
    assert_eq!(
        (cold.placements[0].section, cold.placements[1].section),
        (TextSection::TextUnlikely, TextSection::TextUnlikely)
    );
}
