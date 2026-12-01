//! 2-Stage PGO / BOLT Profile Ingestion, C3 Call-Chain Clustering, ExtTSP Locality Scoring,
//! and Cold Error-Path Outlining (`#28` in `RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`).
//!
//! Deterministic ordered containers (`BTreeMap`, `Vec`) and [`gift_ir::unified_kernel::UnionFind`];
//! zero `unsafe` code and zero external dependencies.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::str::FromStr;

use gift_ir::unified_kernel::UnionFind;

/// Canonical header line for the deterministic text PGO / BOLT profile format.
pub const PGO_PROFILE_HEADER: &str = "GIFT_PGO_BOLT_V1";
/// Default I-cache / page cluster size cap for C3 call-chain clustering (32 KiB).
pub const DEFAULT_MAX_CLUSTER_BYTES: usize = 32_768;
/// Default maximum caller-callee byte distance contributing to the ExtTSP locality score (1 MiB).
pub const DEFAULT_EXT_TSP_MAX_DISTANCE_BYTES: usize = 1_048_576;
/// Fallback function size in bytes when absent from `ProfileData::fn_sizes`.
pub const DEFAULT_FN_SIZE_BYTES: usize = 64;

fn add_sat<K: Ord>(map: &mut BTreeMap<K, u64>, key: K, delta: u64) {
    let e = map.entry(key).or_insert(0);
    *e = e.saturating_add(delta);
}

/// 2-stage PGO / BOLT hardware profile data with deterministic ordered maps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileData {
    /// Intra-procedural control-flow edge counts: `(fn_id, src_block, dst_block) -> count`.
    pub edge_counts: BTreeMap<(u64, u32, u32), u64>,
    /// Inter-procedural directed call counts: `(caller_fn_id, callee_fn_id) -> count`.
    pub call_counts: BTreeMap<(u64, u64), u64>,
    /// Machine-code footprint per function in bytes: `fn_id -> size_bytes`.
    pub fn_sizes: BTreeMap<u64, usize>,
}

impl ProfileData {
    /// Creates an empty profile.
    pub fn new() -> Self {
        Self::default()
    }

    /// Merges another profile using saturating addition for counts and max for sizes.
    pub fn merge(&mut self, other: &Self) {
        for (&edge, &count) in &other.edge_counts {
            add_sat(&mut self.edge_counts, edge, count);
        }
        for (&call, &count) in &other.call_counts {
            add_sat(&mut self.call_counts, call, count);
        }
        for (&fn_id, &size) in &other.fn_sizes {
            let e = self.fn_sizes.entry(fn_id).or_insert(0);
            *e = (*e).max(size);
        }
    }
}

/// Deterministic parser error for the PGO / BOLT text profile format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileParseError {
    pub line: usize,
    pub message: String,
}

impl ProfileParseError {
    fn new(line: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl fmt::Display for ProfileParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PGO profile parse error on line {}: {}",
            self.line, self.message
        )
    }
}

impl std::error::Error for ProfileParseError {}

/// Serializes `ProfileData` into the canonical, deterministic text format.
pub fn format_pgo_profile(profile: &ProfileData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{PGO_PROFILE_HEADER}");
    for (&fn_id, &size) in &profile.fn_sizes {
        let _ = writeln!(out, "FN {fn_id} {size}");
    }
    for (&(caller, callee), &count) in &profile.call_counts {
        let _ = writeln!(out, "CALL {caller} {callee} {count}");
    }
    for (&(fn_id, src, dst), &count) in &profile.edge_counts {
        let _ = writeln!(out, "EDGE {fn_id} {src} {dst} {count}");
    }
    out
}

fn parse_token<T: FromStr>(
    tok: Option<&str>,
    line: usize,
    ty: &str,
    field: &str,
) -> Result<T, ProfileParseError> {
    let raw = tok.ok_or_else(|| ProfileParseError::new(line, format!("missing {field}")))?;
    raw.parse::<T>()
        .map_err(|_| ProfileParseError::new(line, format!("invalid {ty} for {field}: '{raw}'")))
}

fn expect_eol(extra: Option<&str>, line: usize, tag: &str) -> Result<(), ProfileParseError> {
    if extra.is_some() {
        return Err(ProfileParseError::new(
            line,
            format!("unexpected trailing token in {tag} record"),
        ));
    }
    Ok(())
}

/// Parses the canonical PGO / BOLT text profile format produced by [`format_pgo_profile`].
pub fn parse_pgo_profile(input: &str) -> Result<ProfileData, ProfileParseError> {
    let (mut profile, mut header_seen) = (ProfileData::new(), false);
    for (idx, raw_line) in input.lines().enumerate() {
        let (line_no, line) = (idx + 1, raw_line.trim());
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !header_seen {
            if line != PGO_PROFILE_HEADER {
                return Err(ProfileParseError::new(
                    line_no,
                    format!("expected header '{PGO_PROFILE_HEADER}', found '{line}'"),
                ));
            }
            header_seen = true;
            continue;
        }
        let mut parts = line.split_whitespace();
        let tag = parts
            .next()
            .ok_or_else(|| ProfileParseError::new(line_no, "empty record"))?;
        match tag {
            "FN" => {
                let fn_id: u64 = parse_token(parts.next(), line_no, "u64", "fn_id")?;
                let size: usize = parse_token(parts.next(), line_no, "usize", "size_bytes")?;
                expect_eol(parts.next(), line_no, "FN")?;
                profile.fn_sizes.insert(fn_id, size);
            }
            "CALL" => {
                let caller: u64 = parse_token(parts.next(), line_no, "u64", "caller_fn_id")?;
                let callee: u64 = parse_token(parts.next(), line_no, "u64", "callee_fn_id")?;
                let count: u64 = parse_token(parts.next(), line_no, "u64", "count")?;
                expect_eol(parts.next(), line_no, "CALL")?;
                add_sat(&mut profile.call_counts, (caller, callee), count);
            }
            "EDGE" => {
                let fn_id: u64 = parse_token(parts.next(), line_no, "u64", "fn_id")?;
                let src: u32 = parse_token(parts.next(), line_no, "u32", "src_block")?;
                let dst: u32 = parse_token(parts.next(), line_no, "u32", "dst_block")?;
                let count: u64 = parse_token(parts.next(), line_no, "u64", "count")?;
                expect_eol(parts.next(), line_no, "EDGE")?;
                add_sat(&mut profile.edge_counts, (fn_id, src, dst), count);
            }
            other => {
                return Err(ProfileParseError::new(
                    line_no,
                    format!("unknown record tag '{other}'"),
                ));
            }
        }
    }
    if !header_seen {
        return Err(ProfileParseError::new(
            1,
            format!("missing required header '{PGO_PROFILE_HEADER}'"),
        ));
    }
    Ok(profile)
}

/// Target executable section assigned to a laid-out function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextSection {
    /// Hot `.text` section packed contiguously by C3 call chains.
    TextHot,
    /// Cold `.text.unlikely` section for zero-count functions and cold error handlers.
    TextUnlikely,
}

impl TextSection {
    /// Canonical linker section name.
    pub const fn section_name(self) -> &'static str {
        match self {
            Self::TextHot => ".text",
            Self::TextUnlikely => ".text.unlikely",
        }
    }
}

/// Configuration knobs for C3 function layout and ExtTSP locality evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct C3LayoutConfig {
    pub max_cluster_bytes: usize,
    pub max_distance_bytes: usize,
    pub cold_threshold: u64,
}

impl Default for C3LayoutConfig {
    fn default() -> Self {
        Self {
            max_cluster_bytes: DEFAULT_MAX_CLUSTER_BYTES,
            max_distance_bytes: DEFAULT_EXT_TSP_MAX_DISTANCE_BYTES,
            cold_threshold: 1,
        }
    }
}

/// Placement record for a single function in the laid-out code segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedFunction {
    pub fn_id: u64,
    pub section: TextSection,
    pub cluster_id: usize,
    pub byte_offset: usize,
    pub size_bytes: usize,
    pub total_weight: u64,
}

/// Output of C3 (Call-Chain Clustering) function layout planning with exact ExtTSP scores.
#[derive(Debug, Clone, PartialEq)]
pub struct C3LayoutPlan {
    pub hot_order: Vec<u64>,
    pub cold_order: Vec<u64>,
    pub hot_clusters: Vec<Vec<u64>>,
    pub placements: Vec<PlacedFunction>,
    pub before_score: f64,
    pub after_score: f64,
    pub score_delta: f64,
}

#[derive(Debug, Clone)]
struct C3Cluster {
    fns: Vec<u64>,
    size_bytes: usize,
    total_weight: u64,
    active: bool,
}

fn fn_size(profile: &ProfileData, fn_id: u64) -> usize {
    profile
        .fn_sizes
        .get(&fn_id)
        .copied()
        .unwrap_or(DEFAULT_FN_SIZE_BYTES)
}

fn compare_cluster_density_desc(a: &C3Cluster, b: &C3Cluster) -> Ordering {
    let lhs = u128::from(a.total_weight) * (b.size_bytes.max(1) as u128);
    let rhs = u128::from(b.total_weight) * (a.size_bytes.max(1) as u128);
    rhs.cmp(&lhs)
        .then_with(|| b.total_weight.cmp(&a.total_weight))
        .then_with(|| a.fns.first().cmp(&b.fns.first()))
}

/// Computes the exact ExtTSP locality score for a candidate function ordering.
pub fn compute_ext_tsp_score(
    order: &[u64],
    profile: &ProfileData,
    max_distance_bytes: usize,
) -> f64 {
    if order.is_empty() || max_distance_bytes == 0 {
        return 0.0;
    }
    let (mut spans, mut cursor) = (BTreeMap::new(), 0usize);
    for &fn_id in order {
        let end = cursor.saturating_add(fn_size(profile, fn_id));
        spans.insert(fn_id, (cursor, end));
        cursor = end;
    }
    let (max_dist_f, mut score) = (max_distance_bytes as f64, 0.0_f64);
    for (&(caller, callee), &count) in &profile.call_counts {
        if count == 0 {
            continue;
        }
        let (Some(&(c_start, c_end)), Some(&(t_start, t_end))) =
            (spans.get(&caller), spans.get(&callee))
        else {
            continue;
        };
        let weight = count as f64;
        if caller == callee {
            score += weight;
        } else {
            let (gap, factor) = if t_start >= c_end {
                (t_start - c_end, 1.0)
            } else {
                (c_start.saturating_sub(t_end), 0.5)
            };
            if gap < max_distance_bytes {
                score += factor * weight * (1.0 - (gap as f64) / max_dist_f);
            }
        }
    }
    score
}

/// Plans function layout using C3 (Call-Chain Clustering) with the given cluster size cap.
pub fn plan_c3_function_layout(profile: &ProfileData, max_cluster_bytes: usize) -> C3LayoutPlan {
    plan_c3_function_layout_with_config(
        profile,
        C3LayoutConfig {
            max_cluster_bytes,
            ..C3LayoutConfig::default()
        },
    )
}

/// Plans function layout using C3 (Call-Chain Clustering) with explicit configuration.
pub fn plan_c3_function_layout_with_config(
    profile: &ProfileData,
    config: C3LayoutConfig,
) -> C3LayoutPlan {
    let mut weights: BTreeMap<u64, u64> = BTreeMap::new();
    for &fn_id in profile.fn_sizes.keys() {
        weights.entry(fn_id).or_insert(0);
    }
    for (&(caller, callee), &count) in &profile.call_counts {
        add_sat(&mut weights, caller, count);
        if callee != caller {
            add_sat(&mut weights, callee, count);
        }
    }
    for (&(fn_id, _, _), &count) in &profile.edge_counts {
        add_sat(&mut weights, fn_id, count);
    }

    let baseline_order: Vec<u64> = weights.keys().copied().collect();
    let before_score = compute_ext_tsp_score(&baseline_order, profile, config.max_distance_bytes);

    let (mut clusters, mut fn_to_idx, mut cold_order) = (Vec::new(), BTreeMap::new(), Vec::new());
    for &fn_id in &baseline_order {
        let total_weight = weights.get(&fn_id).copied().unwrap_or(0);
        if total_weight >= config.cold_threshold {
            let idx = u32::try_from(clusters.len()).expect("hot function count exceeds u32::MAX");
            clusters.push(C3Cluster {
                fns: vec![fn_id],
                size_bytes: fn_size(profile, fn_id),
                total_weight,
                active: true,
            });
            fn_to_idx.insert(fn_id, idx);
        } else {
            cold_order.push(fn_id);
        }
    }

    let mut hot_edges: Vec<(u64, u64, u64)> = profile
        .call_counts
        .iter()
        .filter_map(|(&(c, t), &n)| {
            (c != t && n > 0 && fn_to_idx.contains_key(&c) && fn_to_idx.contains_key(&t))
                .then_some((c, t, n))
        })
        .collect();
    hot_edges.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });

    // Merge caller->callee chains using `gift_ir::unified_kernel::UnionFind`.
    let mut uf = UnionFind::new(clusters.len());
    for (caller, callee, _) in hot_edges {
        let (Some(&c_idx), Some(&t_idx)) = (fn_to_idx.get(&caller), fn_to_idx.get(&callee)) else {
            continue;
        };
        let (c_root, t_root) = (uf.find(c_idx), uf.find(t_idx));
        if c_root == t_root {
            continue;
        }
        let (ci, ti) = (c_root as usize, t_root as usize);
        let combined_size = clusters[ci]
            .size_bytes
            .saturating_add(clusters[ti].size_bytes);
        if combined_size > config.max_cluster_bytes {
            continue;
        }
        let mut merged_fns = std::mem::take(&mut clusters[ci].fns);
        merged_fns.extend(std::mem::take(&mut clusters[ti].fns));
        let merged_weight = clusters[ci]
            .total_weight
            .saturating_add(clusters[ti].total_weight);
        clusters[ci].active = false;
        clusters[ti].active = false;
        let keep = uf.union(c_root, t_root) as usize;
        clusters[keep] = C3Cluster {
            fns: merged_fns,
            size_bytes: combined_size,
            total_weight: merged_weight,
            active: true,
        };
    }

    let mut active_clusters: Vec<C3Cluster> = clusters.into_iter().filter(|c| c.active).collect();
    active_clusters.sort_by(compare_cluster_density_desc);

    let (mut hot_order, mut hot_clusters) = (Vec::new(), Vec::with_capacity(active_clusters.len()));
    let (mut placements, mut byte_offset) = (Vec::with_capacity(baseline_order.len()), 0usize);
    let mut push_placed = |fn_id: u64, section: TextSection, cluster_id: usize| {
        let size_bytes = fn_size(profile, fn_id);
        placements.push(PlacedFunction {
            fn_id,
            section,
            cluster_id,
            byte_offset,
            size_bytes,
            total_weight: weights.get(&fn_id).copied().unwrap_or(0),
        });
        byte_offset = byte_offset.saturating_add(size_bytes);
    };

    for (cluster_id, cluster) in active_clusters.into_iter().enumerate() {
        for &fn_id in &cluster.fns {
            hot_order.push(fn_id);
            push_placed(fn_id, TextSection::TextHot, cluster_id);
        }
        hot_clusters.push(cluster.fns);
    }
    let cold_cid = hot_clusters.len();
    for &fn_id in &cold_order {
        push_placed(fn_id, TextSection::TextUnlikely, cold_cid);
    }

    let mut final_order = Vec::with_capacity(hot_order.len() + cold_order.len());
    final_order.extend_from_slice(&hot_order);
    final_order.extend_from_slice(&cold_order);
    let after_score = compute_ext_tsp_score(&final_order, profile, config.max_distance_bytes);
    C3LayoutPlan {
        hot_order,
        cold_order,
        hot_clusters,
        placements,
        before_score,
        after_score,
        score_delta: after_score - before_score,
    }
}

/// Semantic category of a basic block for cold error-path outlining.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockKind {
    Normal,
    ErrorFormat,
    Trap,
    Unreachable,
}

/// Basic-block profile record consumed by [`plan_cold_outlining`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasicBlockProfile {
    pub fn_id: u64,
    pub block_id: u32,
    pub kind: BlockKind,
    pub size_bytes: usize,
    pub exec_count: u64,
    pub is_entry: bool,
}

/// Cold error-path outlining plan separating hot blocks (`.text`) from cold blocks (`.text.unlikely`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColdOutlinePlan {
    pub hot_blocks: Vec<u32>,
    pub cold_section_blocks: Vec<u32>,
    pub estimated_icache_savings_bytes: usize,
}

/// Returns `true` when a basic block qualifies for outlining into `.text.unlikely`.
pub const fn is_cold_outline_candidate(block: &BasicBlockProfile) -> bool {
    !block.is_entry
        && (block.exec_count == 0
            || matches!(
                block.kind,
                BlockKind::ErrorFormat | BlockKind::Trap | BlockKind::Unreachable
            ))
}

/// Derives per-block execution counts for a function from [`ProfileData::edge_counts`].
pub fn block_exec_counts_from_profile(profile: &ProfileData, fn_id: u64) -> BTreeMap<u32, u64> {
    let (mut incoming, mut outgoing) = (BTreeMap::new(), BTreeMap::new());
    for (&(edge_fn, src, dst), &count) in &profile.edge_counts {
        if edge_fn == fn_id {
            add_sat(&mut outgoing, src, count);
            add_sat(&mut incoming, dst, count);
        }
    }
    let mut counts: BTreeMap<u32, u64> = outgoing
        .into_iter()
        .map(|(bb, out_sum)| (bb, out_sum.max(incoming.get(&bb).copied().unwrap_or(0))))
        .collect();
    for (bb, in_sum) in incoming {
        counts.entry(bb).or_insert(in_sum);
    }
    counts
}

/// Plans cold error-path outlining across a function's basic blocks.
pub fn plan_cold_outlining(blocks: &[BasicBlockProfile]) -> ColdOutlinePlan {
    let mut ordered: Vec<&BasicBlockProfile> = blocks.iter().collect();
    ordered.sort_by_key(|b| b.block_id);
    let (mut hot_blocks, mut cold_section_blocks, mut savings) = (Vec::new(), Vec::new(), 0usize);
    for block in ordered {
        if is_cold_outline_candidate(block) {
            cold_section_blocks.push(block.block_id);
            savings = savings.saturating_add(block.size_bytes);
        } else {
            hot_blocks.push(block.block_id);
        }
    }
    ColdOutlinePlan {
        hot_blocks,
        cold_section_blocks,
        estimated_icache_savings_bytes: savings,
    }
}

/// Enriches basic-block profiles from [`ProfileData::edge_counts`] before computing [`ColdOutlinePlan`].
pub fn plan_cold_outlining_with_profile(
    fn_id: u64,
    blocks: &[BasicBlockProfile],
    profile: &ProfileData,
) -> ColdOutlinePlan {
    let edge_derived = block_exec_counts_from_profile(profile, fn_id);
    let enriched: Vec<BasicBlockProfile> = blocks
        .iter()
        .filter(|b| b.fn_id == fn_id)
        .map(|b| BasicBlockProfile {
            exec_count: b
                .exec_count
                .max(edge_derived.get(&b.block_id).copied().unwrap_or(0)),
            ..*b
        })
        .collect();
    plan_cold_outlining(&enriched)
}

#[cfg(test)]
mod tests {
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
            empty.hot_order.is_empty()
                && empty.cold_order.is_empty()
                && empty.placements.is_empty()
        );
        assert!(empty.before_score.abs() < 1e-9 && empty.after_score.abs() < 1e-9);

        let cold = plan_c3_function_layout(
            &mk_profile(&[(5, 128), (2, 256)], &[], &[]),
            DEFAULT_MAX_CLUSTER_BYTES,
        );
        assert!(
            cold.hot_order.is_empty()
                && cold.cold_order == vec![2, 5]
                && cold.placements.len() == 2
        );
        assert_eq!(
            (cold.placements[0].section, cold.placements[1].section),
            (TextSection::TextUnlikely, TextSection::TextUnlikely)
        );
    }
}
