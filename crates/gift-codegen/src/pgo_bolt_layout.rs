//! 2-Stage PGO / BOLT Profile Ingestion, C3 Call-Chain Clustering, ExtTSP Locality Scoring,
//! and Cold Error-Path Outlining (`#28` in `RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`).
//!
//! All data structures use deterministic ordered containers (`BTreeMap`, `BTreeSet`, `Vec`)
//! with zero `unsafe` code and zero external crate dependencies, guaranteeing byte-exact
//! reproducibility across hosts.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Canonical header line for the deterministic text PGO / BOLT profile format.
pub const PGO_PROFILE_HEADER: &str = "GIFT_PGO_BOLT_V1";

/// Default I-cache / page cluster size cap for C3 call-chain clustering (32 KiB).
pub const DEFAULT_MAX_CLUSTER_BYTES: usize = 32_768;

/// Default maximum caller-callee byte distance contributing to the ExtTSP locality score (1 MiB).
pub const DEFAULT_EXT_TSP_MAX_DISTANCE_BYTES: usize = 1_048_576;

/// Fallback function size in bytes when a function appears in call/edge records without an
/// explicit entry in `ProfileData::fn_sizes`.
pub const DEFAULT_FN_SIZE_BYTES: usize = 64;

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

    /// Merges another profile (e.g. Stage-2 BOLT hardware sampling) into `self`
    /// using saturating addition for edge/call counts and max size for function sizes.
    pub fn merge(&mut self, other: &Self) {
        for (&edge, &count) in &other.edge_counts {
            let entry = self.edge_counts.entry(edge).or_insert(0);
            *entry = entry.saturating_add(count);
        }
        for (&call, &count) in &other.call_counts {
            let entry = self.call_counts.entry(call).or_insert(0);
            *entry = entry.saturating_add(count);
        }
        for (&fn_id, &size) in &other.fn_sizes {
            let entry = self.fn_sizes.entry(fn_id).or_insert(0);
            if size > *entry {
                *entry = size;
            }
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
        write!(f, "PGO profile parse error on line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ProfileParseError {}

/// Serializes `ProfileData` into the canonical, deterministic text format.
///
/// Output ordering is strictly determined by `BTreeMap` key order:
/// 1. Header (`GIFT_PGO_BOLT_V1`)
/// 2. `FN <fn_id> <size_bytes>`
/// 3. `CALL <caller_fn_id> <callee_fn_id> <count>`
/// 4. `EDGE <fn_id> <src_block> <dst_block> <count>`
pub fn format_pgo_profile(profile: &ProfileData) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{PGO_PROFILE_HEADER}");

    for (&fn_id, &size_bytes) in &profile.fn_sizes {
        let _ = writeln!(out, "FN {fn_id} {size_bytes}");
    }
    for (&(caller, callee), &count) in &profile.call_counts {
        let _ = writeln!(out, "CALL {caller} {callee} {count}");
    }
    for (&(fn_id, src_block, dst_block), &count) in &profile.edge_counts {
        let _ = writeln!(out, "EDGE {fn_id} {src_block} {dst_block} {count}");
    }

    out
}

/// Parses the canonical PGO / BOLT text profile format produced by [`format_pgo_profile`].
///
/// Blank lines and `#`-prefixed comments are ignored. Duplicate `CALL` or `EDGE` records
/// accumulate with saturating addition so multi-run profiles can be concatenated directly.
pub fn parse_pgo_profile(input: &str) -> Result<ProfileData, ProfileParseError> {
    let mut profile = ProfileData::new();
    let mut header_seen = false;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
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
                let fn_id = parse_u64_token(parts.next(), line_no, "fn_id")?;
                let size_bytes = parse_usize_token(parts.next(), line_no, "size_bytes")?;
                if parts.next().is_some() {
                    return Err(ProfileParseError::new(
                        line_no,
                        "unexpected trailing token in FN record",
                    ));
                }
                profile.fn_sizes.insert(fn_id, size_bytes);
            }
            "CALL" => {
                let caller = parse_u64_token(parts.next(), line_no, "caller_fn_id")?;
                let callee = parse_u64_token(parts.next(), line_no, "callee_fn_id")?;
                let count = parse_u64_token(parts.next(), line_no, "count")?;
                if parts.next().is_some() {
                    return Err(ProfileParseError::new(
                        line_no,
                        "unexpected trailing token in CALL record",
                    ));
                }
                let entry = profile.call_counts.entry((caller, callee)).or_insert(0);
                *entry = entry.saturating_add(count);
            }
            "EDGE" => {
                let fn_id = parse_u64_token(parts.next(), line_no, "fn_id")?;
                let src_block = parse_u32_token(parts.next(), line_no, "src_block")?;
                let dst_block = parse_u32_token(parts.next(), line_no, "dst_block")?;
                let count = parse_u64_token(parts.next(), line_no, "count")?;
                if parts.next().is_some() {
                    return Err(ProfileParseError::new(
                        line_no,
                        "unexpected trailing token in EDGE record",
                    ));
                }
                let entry = profile
                    .edge_counts
                    .entry((fn_id, src_block, dst_block))
                    .or_insert(0);
                *entry = entry.saturating_add(count);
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

fn parse_u64_token(
    token: Option<&str>,
    line: usize,
    field: &str,
) -> Result<u64, ProfileParseError> {
    let raw = token.ok_or_else(|| ProfileParseError::new(line, format!("missing {field}")))?;
    raw.parse::<u64>()
        .map_err(|_| ProfileParseError::new(line, format!("invalid u64 for {field}: '{raw}'")))
}

fn parse_u32_token(
    token: Option<&str>,
    line: usize,
    field: &str,
) -> Result<u32, ProfileParseError> {
    let raw = token.ok_or_else(|| ProfileParseError::new(line, format!("missing {field}")))?;
    raw.parse::<u32>()
        .map_err(|_| ProfileParseError::new(line, format!("invalid u32 for {field}: '{raw}'")))
}

fn parse_usize_token(
    token: Option<&str>,
    line: usize,
    field: &str,
) -> Result<usize, ProfileParseError> {
    let raw = token.ok_or_else(|| ProfileParseError::new(line, format!("missing {field}")))?;
    raw.parse::<usize>()
        .map_err(|_| ProfileParseError::new(line, format!("invalid usize for {field}: '{raw}'")))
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
    /// Page / I-cache cluster size cap in bytes (default: `32_768`).
    pub max_cluster_bytes: usize,
    /// Maximum byte distance contributing to the ExtTSP locality score (default: `1_048_576`).
    pub max_distance_bytes: usize,
    /// Minimum total execution weight (calls + edges) required to stay in `.text`.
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
    /// Linear byte offset within the executable code segment (`.text` followed by `.text.unlikely`).
    pub byte_offset: usize,
    pub size_bytes: usize,
    pub total_weight: u64,
}

/// Output of C3 (Call-Chain Clustering) function layout planning with exact ExtTSP scores.
#[derive(Debug, Clone, PartialEq)]
pub struct C3LayoutPlan {
    /// Hot functions placed contiguously at the front of `.text`.
    pub hot_order: Vec<u64>,
    /// Cold / zero-count functions sunk to `.text.unlikely`.
    pub cold_order: Vec<u64>,
    /// Individual merged hot call-chain clusters in final `.text` order.
    pub hot_clusters: Vec<Vec<u64>>,
    /// Complete function placement table (`.text` hot functions followed by `.text.unlikely`).
    pub placements: Vec<PlacedFunction>,
    /// Exact ExtTSP locality score on the baseline (`fn_id`-sorted) layout.
    pub before_score: f64,
    /// Exact ExtTSP locality score on the C3-clustered layout.
    pub after_score: f64,
    /// Net ExtTSP score improvement (`after_score - before_score`).
    pub score_delta: f64,
}

#[derive(Debug, Clone)]
struct C3Cluster {
    fns: Vec<u64>,
    size_bytes: usize,
    total_weight: u64,
    active: bool,
}

fn function_size_bytes(profile: &ProfileData, fn_id: u64) -> usize {
    profile
        .fn_sizes
        .get(&fn_id)
        .copied()
        .unwrap_or(DEFAULT_FN_SIZE_BYTES)
}

fn compare_cluster_density_desc(a: &C3Cluster, b: &C3Cluster) -> Ordering {
    let a_size = a.size_bytes.max(1) as u128;
    let b_size = b.size_bytes.max(1) as u128;
    let lhs = u128::from(a.total_weight) * b_size;
    let rhs = u128::from(b.total_weight) * a_size;
    rhs.cmp(&lhs)
        .then_with(|| b.total_weight.cmp(&a.total_weight))
        .then_with(|| a.fns.first().cmp(&b.fns.first()))
}

/// Computes the exact ExtTSP (Extended Traveling Salesman Problem) locality score
/// for a candidate function ordering.
///
/// - Adjacent forward calls (`callee` immediately follows `caller`) earn full weight `count`.
/// - Non-adjacent forward calls within `max_distance_bytes` earn `count * (1.0 - gap / max_dist)`.
/// - Backward calls within `max_distance_bytes` earn `0.5 * count * (1.0 - gap / max_dist)`.
/// - Self-recursive calls (`caller == callee`) earn full weight `count`.
/// - Calls spanning `>= max_distance_bytes` contribute `0.0`.
pub fn compute_ext_tsp_score(
    order: &[u64],
    profile: &ProfileData,
    max_distance_bytes: usize,
) -> f64 {
    if order.is_empty() || max_distance_bytes == 0 {
        return 0.0;
    }

    let mut spans: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
    let mut cursor: usize = 0;
    for &fn_id in order {
        let size = function_size_bytes(profile, fn_id);
        let end = cursor.saturating_add(size);
        spans.insert(fn_id, (cursor, end));
        cursor = end;
    }

    let max_dist_f = max_distance_bytes as f64;
    let mut score = 0.0_f64;

    for (&(caller, callee), &count) in &profile.call_counts {
        if count == 0 {
            continue;
        }
        let Some(&(caller_start, caller_end)) = spans.get(&caller) else {
            continue;
        };
        let Some(&(callee_start, callee_end)) = spans.get(&callee) else {
            continue;
        };

        let weight = count as f64;
        if caller == callee {
            score += weight;
            continue;
        }

        if callee_start >= caller_end {
            let gap = callee_start - caller_end;
            if gap < max_distance_bytes {
                score += weight * (1.0 - (gap as f64) / max_dist_f);
            }
        } else {
            let gap = caller_start.saturating_sub(callee_end);
            if gap < max_distance_bytes {
                score += 0.5 * weight * (1.0 - (gap as f64) / max_dist_f);
            }
        }
    }

    score
}

/// Plans function layout using C3 (Call-Chain Clustering, Ottoni & Maher / Facebook BOLT)
/// with the given page/I-cache cluster size cap (typically [`DEFAULT_MAX_CLUSTER_BYTES`] = 32 KiB).
pub fn plan_c3_function_layout(profile: &ProfileData, max_cluster_bytes: usize) -> C3LayoutPlan {
    let config = C3LayoutConfig {
        max_cluster_bytes,
        ..C3LayoutConfig::default()
    };
    plan_c3_function_layout_with_config(profile, config)
}

/// Plans function layout using C3 (Call-Chain Clustering) with explicit configuration.
pub fn plan_c3_function_layout_with_config(
    profile: &ProfileData,
    config: C3LayoutConfig,
) -> C3LayoutPlan {
    // 1. Collect the deterministic universe of all known functions and their total activity weight.
    let mut all_fns: BTreeSet<u64> = BTreeSet::new();
    let mut weights: BTreeMap<u64, u64> = BTreeMap::new();

    for &fn_id in profile.fn_sizes.keys() {
        all_fns.insert(fn_id);
        weights.entry(fn_id).or_insert(0);
    }
    for (&(caller, callee), &count) in &profile.call_counts {
        all_fns.insert(caller);
        all_fns.insert(callee);
        let c_entry = weights.entry(caller).or_insert(0);
        *c_entry = c_entry.saturating_add(count);
        if callee != caller {
            let t_entry = weights.entry(callee).or_insert(0);
            *t_entry = t_entry.saturating_add(count);
        }
    }
    for (&(fn_id, _src, _dst), &count) in &profile.edge_counts {
        all_fns.insert(fn_id);
        let entry = weights.entry(fn_id).or_insert(0);
        *entry = entry.saturating_add(count);
    }

    let baseline_order: Vec<u64> = all_fns.iter().copied().collect();
    let before_score =
        compute_ext_tsp_score(&baseline_order, profile, config.max_distance_bytes);

    // 2. Partition hot functions (.text) vs cold/zero-count functions (.text.unlikely).
    let mut clusters: Vec<C3Cluster> = Vec::new();
    let mut fn_to_cluster: BTreeMap<u64, usize> = BTreeMap::new();
    let mut cold_order: Vec<u64> = Vec::new();

    for &fn_id in &baseline_order {
        let total_weight = weights.get(&fn_id).copied().unwrap_or(0);
        if total_weight >= config.cold_threshold {
            let cid = clusters.len();
            clusters.push(C3Cluster {
                fns: vec![fn_id],
                size_bytes: function_size_bytes(profile, fn_id),
                total_weight,
                active: true,
            });
            fn_to_cluster.insert(fn_id, cid);
        } else {
            cold_order.push(fn_id);
        }
    }

    // 3. Sort hot-to-hot call edges in descending call_count order (deterministic tie-break).
    let mut hot_edges: Vec<(u64, u64, u64)> = profile
        .call_counts
        .iter()
        .filter_map(|(&(caller, callee), &count)| {
            if caller != callee
                && count > 0
                && fn_to_cluster.contains_key(&caller)
                && fn_to_cluster.contains_key(&callee)
            {
                Some((caller, callee, count))
            } else {
                None
            }
        })
        .collect();

    hot_edges.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });

    // 4. Greedily merge caller-callee chains while respecting `max_cluster_bytes`.
    for (caller, callee, _count) in hot_edges {
        let Some(&caller_cid) = fn_to_cluster.get(&caller) else {
            continue;
        };
        let Some(&callee_cid) = fn_to_cluster.get(&callee) else {
            continue;
        };
        if caller_cid == callee_cid {
            continue;
        }

        let combined_size = clusters[caller_cid]
            .size_bytes
            .saturating_add(clusters[callee_cid].size_bytes);
        if combined_size > config.max_cluster_bytes {
            continue;
        }

        let moved_fns = std::mem::take(&mut clusters[callee_cid].fns);
        let moved_weight = clusters[callee_cid].total_weight;
        clusters[callee_cid].size_bytes = 0;
        clusters[callee_cid].total_weight = 0;
        clusters[callee_cid].active = false;

        for &moved_fn in &moved_fns {
            fn_to_cluster.insert(moved_fn, caller_cid);
        }
        clusters[caller_cid].fns.extend(moved_fns);
        clusters[caller_cid].size_bytes = combined_size;
        clusters[caller_cid].total_weight =
            clusters[caller_cid].total_weight.saturating_add(moved_weight);
    }

    // 5. Sort surviving hot clusters by descending execution density (weight / size_bytes).
    let mut active_clusters: Vec<C3Cluster> =
        clusters.into_iter().filter(|c| c.active).collect();
    active_clusters.sort_by(compare_cluster_density_desc);

    let mut hot_order: Vec<u64> = Vec::new();
    let mut hot_clusters: Vec<Vec<u64>> = Vec::with_capacity(active_clusters.len());
    let mut placements: Vec<PlacedFunction> = Vec::with_capacity(baseline_order.len());
    let mut byte_offset: usize = 0;

    for (cluster_id, cluster) in active_clusters.into_iter().enumerate() {
        for &fn_id in &cluster.fns {
            let size_bytes = function_size_bytes(profile, fn_id);
            let total_weight = weights.get(&fn_id).copied().unwrap_or(0);
            hot_order.push(fn_id);
            placements.push(PlacedFunction {
                fn_id,
                section: TextSection::TextHot,
                cluster_id,
                byte_offset,
                size_bytes,
                total_weight,
            });
            byte_offset = byte_offset.saturating_add(size_bytes);
        }
        hot_clusters.push(cluster.fns);
    }

    let cold_cluster_id = hot_clusters.len();
    for &fn_id in &cold_order {
        let size_bytes = function_size_bytes(profile, fn_id);
        let total_weight = weights.get(&fn_id).copied().unwrap_or(0);
        placements.push(PlacedFunction {
            fn_id,
            section: TextSection::TextUnlikely,
            cluster_id: cold_cluster_id,
            byte_offset,
            size_bytes,
            total_weight,
        });
        byte_offset = byte_offset.saturating_add(size_bytes);
    }

    let mut final_order = Vec::with_capacity(hot_order.len() + cold_order.len());
    final_order.extend_from_slice(&hot_order);
    final_order.extend_from_slice(&cold_order);

    let after_score = compute_ext_tsp_score(&final_order, profile, config.max_distance_bytes);
    let score_delta = after_score - before_score;

    C3LayoutPlan {
        hot_order,
        cold_order,
        hot_clusters,
        placements,
        before_score,
        after_score,
        score_delta,
    }
}

/// Semantic category of a basic block for cold error-path outlining.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockKind {
    /// Standard control-flow block.
    Normal,
    /// Diagnostic / error-formatting path (cold by construction).
    ErrorFormat,
    /// Deterministic trap block (overflow, bounds fault, contract violation).
    Trap,
    /// Unreachable terminator block.
    Unreachable,
}

/// Basic-block profile record consumed by [`plan_cold_outlining`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasicBlockProfile {
    pub fn_id: u64,
    pub block_id: u32,
    pub kind: BlockKind,
    /// Estimated machine-code size of the block in bytes.
    pub size_bytes: usize,
    /// Observed execution count from PGO / BOLT sampling.
    pub exec_count: u64,
    /// Function entry blocks remain in `.text` to preserve entry-point locality.
    pub is_entry: bool,
}

/// Cold error-path outlining plan separating hot blocks (`.text`) from cold blocks
/// outlined into `.text.unlikely`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColdOutlinePlan {
    /// Block IDs retained inline on the hot `.text` path.
    pub hot_blocks: Vec<u32>,
    /// Cold error / trap / formatting / zero-count block IDs outlined to `.text.unlikely`.
    pub cold_section_blocks: Vec<u32>,
    /// Total hot I-cache bytes reclaimed by moving `cold_section_blocks` out of `.text`.
    pub estimated_icache_savings_bytes: usize,
}

/// Returns `true` when a basic block qualifies for outlining into `.text.unlikely`.
pub const fn is_cold_outline_candidate(block: &BasicBlockProfile) -> bool {
    if block.is_entry {
        return false;
    }
    block.exec_count == 0
        || matches!(
            block.kind,
            BlockKind::ErrorFormat | BlockKind::Trap | BlockKind::Unreachable
        )
}

/// Derives per-block execution counts for a function from [`ProfileData::edge_counts`].
///
/// Each block's count is the maximum of its incoming edge sum and outgoing edge sum.
pub fn block_exec_counts_from_profile(
    profile: &ProfileData,
    fn_id: u64,
) -> BTreeMap<u32, u64> {
    let mut incoming: BTreeMap<u32, u64> = BTreeMap::new();
    let mut outgoing: BTreeMap<u32, u64> = BTreeMap::new();

    for (&(edge_fn, src, dst), &count) in &profile.edge_counts {
        if edge_fn != fn_id {
            continue;
        }
        let out_entry = outgoing.entry(src).or_insert(0);
        *out_entry = out_entry.saturating_add(count);
        let in_entry = incoming.entry(dst).or_insert(0);
        *in_entry = in_entry.saturating_add(count);
    }

    let mut counts: BTreeMap<u32, u64> = BTreeMap::new();
    for (&bb, &out_sum) in &outgoing {
        let in_sum = incoming.get(&bb).copied().unwrap_or(0);
        counts.insert(bb, out_sum.max(in_sum));
    }
    for (&bb, &in_sum) in &incoming {
        counts.entry(bb).or_insert(in_sum);
    }

    counts
}

/// Plans cold error-path outlining across a function's basic blocks.
///
/// Non-entry blocks with `exec_count == 0` or kind `ErrorFormat` / `Trap` / `Unreachable`
/// are placed in `cold_section_blocks` (`.text.unlikely`), while remaining blocks stay
/// in `hot_blocks` (`.text`). Both output lists are deterministically ordered by `block_id`.
pub fn plan_cold_outlining(blocks: &[BasicBlockProfile]) -> ColdOutlinePlan {
    let mut ordered: Vec<&BasicBlockProfile> = blocks.iter().collect();
    ordered.sort_by_key(|b| b.block_id);

    let mut hot_blocks = Vec::new();
    let mut cold_section_blocks = Vec::new();
    let mut estimated_icache_savings_bytes: usize = 0;

    for block in ordered {
        if is_cold_outline_candidate(block) {
            cold_section_blocks.push(block.block_id);
            estimated_icache_savings_bytes =
                estimated_icache_savings_bytes.saturating_add(block.size_bytes);
        } else {
            hot_blocks.push(block.block_id);
        }
    }

    ColdOutlinePlan {
        hot_blocks,
        cold_section_blocks,
        estimated_icache_savings_bytes,
    }
}

/// Convenience entry point that enriches a function's basic-block profiles from
/// [`ProfileData::edge_counts`] before computing the [`ColdOutlinePlan`].
pub fn plan_cold_outlining_with_profile(
    fn_id: u64,
    blocks: &[BasicBlockProfile],
    profile: &ProfileData,
) -> ColdOutlinePlan {
    let edge_derived = block_exec_counts_from_profile(profile, fn_id);
    let enriched: Vec<BasicBlockProfile> = blocks
        .iter()
        .filter(|b| b.fn_id == fn_id)
        .map(|b| {
            let derived = edge_derived.get(&b.block_id).copied().unwrap_or(0);
            BasicBlockProfile {
                exec_count: b.exec_count.max(derived),
                ..*b
            }
        })
        .collect();
    plan_cold_outlining(&enriched)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_format_and_parse_roundtrip() {
        let mut profile = ProfileData::new();
        profile.fn_sizes.insert(1, 512);
        profile.fn_sizes.insert(2, 1024);
        profile.fn_sizes.insert(9, 256);
        profile.call_counts.insert((1, 2), 50_000);
        profile.call_counts.insert((2, 9), 12_500);
        profile.edge_counts.insert((1, 0, 1), 50_000);
        profile.edge_counts.insert((1, 0, 2), 0);

        let formatted = format_pgo_profile(&profile);
        assert!(formatted.starts_with(PGO_PROFILE_HEADER));

        let parsed = parse_pgo_profile(&formatted).expect("valid formatted profile must parse");
        assert_eq!(parsed, profile);

        // Deterministic serialization: formatting twice yields identical bytes.
        assert_eq!(format_pgo_profile(&parsed), formatted);
    }

    #[test]
    fn test_profile_parse_comments_and_rejects_bad_header() {
        let text = "\
# Stage-1 PGO + Stage-2 BOLT merged profile
GIFT_PGO_BOLT_V1

# Function sizes
FN 10 256
FN 20 512
CALL 10 20 400
CALL 10 20 600
EDGE 10 0 1 1000
";
        let parsed = parse_pgo_profile(text).expect("valid profile with comments must parse");
        assert_eq!(parsed.fn_sizes.get(&10), Some(&256));
        assert_eq!(parsed.fn_sizes.get(&20), Some(&512));
        assert_eq!(parsed.call_counts.get(&(10, 20)), Some(&1000));
        assert_eq!(parsed.edge_counts.get(&(10, 0, 1)), Some(&1000));

        let err = parse_pgo_profile("WRONG_HEADER\nFN 1 64\n")
            .expect_err("invalid header must return error");
        assert_eq!(err.line, 1);
    }

    #[test]
    fn test_profile_merge_two_stage() {
        let mut stage1 = ProfileData::new();
        stage1.fn_sizes.insert(1, 300);
        stage1.edge_counts.insert((1, 0, 1), 1000);

        let mut stage2 = ProfileData::new();
        stage2.fn_sizes.insert(1, 320);
        stage2.fn_sizes.insert(2, 640);
        stage2.call_counts.insert((1, 2), 900);
        stage2.edge_counts.insert((1, 0, 1), 500);

        stage1.merge(&stage2);
        assert_eq!(stage1.fn_sizes.get(&1), Some(&320));
        assert_eq!(stage1.fn_sizes.get(&2), Some(&640));
        assert_eq!(stage1.call_counts.get(&(1, 2)), Some(&900));
        assert_eq!(stage1.edge_counts.get(&(1, 0, 1)), Some(&1500));
    }

    #[test]
    fn test_c3_hot_chain_clustering_sinks_cold_handlers_and_improves_ext_tsp() {
        let mut profile = ProfileData::new();
        // Hot call chain: 10 -> 50 -> 90, separated in baseline order by huge cold error handlers.
        profile.fn_sizes.insert(10, 512);
        profile.fn_sizes.insert(20, 16_384);
        profile.fn_sizes.insert(30, 16_384);
        profile.fn_sizes.insert(40, 16_384);
        profile.fn_sizes.insert(50, 512);
        profile.fn_sizes.insert(60, 16_384);
        profile.fn_sizes.insert(70, 16_384);
        profile.fn_sizes.insert(80, 16_384);
        profile.fn_sizes.insert(90, 512);

        profile.call_counts.insert((10, 50), 100_000);
        profile.call_counts.insert((50, 90), 80_000);

        let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);

        // Hot caller/callee chain is placed contiguously at the front of `.text`.
        assert_eq!(plan.hot_order, vec![10, 50, 90]);
        assert_eq!(plan.hot_clusters, vec![vec![10, 50, 90]]);

        // All zero-count cold error handlers sink to `.text.unlikely`.
        assert_eq!(plan.cold_order, vec![20, 30, 40, 60, 70, 80]);

        for placed in &plan.placements {
            if plan.hot_order.contains(&placed.fn_id) {
                assert_eq!(placed.section, TextSection::TextHot);
                assert_eq!(placed.section.section_name(), ".text");
            } else {
                assert_eq!(placed.section, TextSection::TextUnlikely);
                assert_eq!(placed.section.section_name(), ".text.unlikely");
            }
        }

        // Exact ExtTSP locality score strictly improves after C3 clustering.
        assert!(plan.after_score > plan.before_score);
        assert!(plan.score_delta > 0.0);
        // Adjacent forward calls (10->50 and 50->90) achieve the exact maximum score 180_000.0.
        assert!((plan.after_score - 180_000.0).abs() < 1e-6);
    }

    #[test]
    fn test_c3_respects_max_cluster_bytes_cap() {
        let mut profile = ProfileData::new();
        profile.fn_sizes.insert(1, 16_384);
        profile.fn_sizes.insert(2, 16_384);
        profile.fn_sizes.insert(3, 16_384);
        profile.call_counts.insert((1, 2), 10_000);
        profile.call_counts.insert((2, 3), 5_000);

        let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);

        // 1 + 2 = 32_768 fits the cap; merging 3 would exceed 32_768 so it stays in its own cluster.
        assert_eq!(plan.hot_clusters.len(), 2);
        assert_eq!(plan.hot_clusters[0], vec![1, 2]);
        assert_eq!(plan.hot_clusters[1], vec![3]);
        assert_eq!(plan.hot_order, vec![1, 2, 3]);
        assert!(plan.cold_order.is_empty());
    }

    #[test]
    fn test_c3_backward_hot_call_becomes_forward_adjacent() {
        let mut profile = ProfileData::new();
        profile.fn_sizes.insert(1, 256);
        profile.fn_sizes.insert(50, 32_768);
        profile.fn_sizes.insert(100, 256);
        // Baseline order [1, 50, 100] has 100 -> 1 as a distant backward call.
        profile.call_counts.insert((100, 1), 20_000);

        let plan = plan_c3_function_layout(&profile, DEFAULT_MAX_CLUSTER_BYTES);

        assert_eq!(plan.hot_order, vec![100, 1]);
        assert_eq!(plan.cold_order, vec![50]);
        assert!(plan.after_score > plan.before_score);
        assert!((plan.after_score - 20_000.0).abs() < 1e-6);
    }

    #[test]
    fn test_cold_outlining_identifies_zero_count_trap_and_error_blocks() {
        let blocks = [
            BasicBlockProfile {
                fn_id: 7,
                block_id: 0,
                kind: BlockKind::Normal,
                size_bytes: 96,
                exec_count: 10_000,
                is_entry: true,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 1,
                kind: BlockKind::Normal,
                size_bytes: 128,
                exec_count: 10_000,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 2,
                kind: BlockKind::Normal,
                size_bytes: 64,
                exec_count: 9_999,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 3,
                kind: BlockKind::ErrorFormat,
                size_bytes: 256,
                exec_count: 0,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 4,
                kind: BlockKind::Trap,
                size_bytes: 64,
                exec_count: 1,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 5,
                kind: BlockKind::Unreachable,
                size_bytes: 32,
                exec_count: 0,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 7,
                block_id: 6,
                kind: BlockKind::Normal,
                size_bytes: 128,
                exec_count: 0,
                is_entry: false,
            },
        ];

        let plan = plan_cold_outlining(&blocks);
        assert_eq!(plan.hot_blocks, vec![0, 1, 2]);
        assert_eq!(plan.cold_section_blocks, vec![3, 4, 5, 6]);
        assert_eq!(plan.estimated_icache_savings_bytes, 256 + 64 + 32 + 128);
    }

    #[test]
    fn test_cold_outlining_with_profile_edge_counts() {
        let mut profile = ProfileData::new();
        profile.edge_counts.insert((42, 0, 1), 5_000);
        profile.edge_counts.insert((42, 1, 2), 5_000);
        profile.edge_counts.insert((42, 1, 3), 0);

        let blocks = [
            BasicBlockProfile {
                fn_id: 42,
                block_id: 0,
                kind: BlockKind::Normal,
                size_bytes: 64,
                exec_count: 0,
                is_entry: true,
            },
            BasicBlockProfile {
                fn_id: 42,
                block_id: 1,
                kind: BlockKind::Normal,
                size_bytes: 128,
                exec_count: 0,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 42,
                block_id: 2,
                kind: BlockKind::Normal,
                size_bytes: 64,
                exec_count: 0,
                is_entry: false,
            },
            BasicBlockProfile {
                fn_id: 42,
                block_id: 3,
                kind: BlockKind::Trap,
                size_bytes: 192,
                exec_count: 0,
                is_entry: false,
            },
        ];

        let plan = plan_cold_outlining_with_profile(42, &blocks, &profile);
        assert_eq!(plan.hot_blocks, vec![0, 1, 2]);
        assert_eq!(plan.cold_section_blocks, vec![3]);
        assert_eq!(plan.estimated_icache_savings_bytes, 192);
    }

    #[test]
    fn test_c3_empty_and_all_cold_profiles() {
        let empty = ProfileData::new();
        let empty_plan = plan_c3_function_layout(&empty, DEFAULT_MAX_CLUSTER_BYTES);
        assert!(empty_plan.hot_order.is_empty());
        assert!(empty_plan.cold_order.is_empty());
        assert!(empty_plan.placements.is_empty());
        assert!(empty_plan.before_score.abs() < 1e-9);
        assert!(empty_plan.after_score.abs() < 1e-9);

        let mut all_cold = ProfileData::new();
        all_cold.fn_sizes.insert(5, 128);
        all_cold.fn_sizes.insert(2, 256);
        let cold_plan = plan_c3_function_layout(&all_cold, DEFAULT_MAX_CLUSTER_BYTES);
        assert!(cold_plan.hot_order.is_empty());
        assert_eq!(cold_plan.cold_order, vec![2, 5]);
        assert_eq!(cold_plan.placements.len(), 2);
        assert_eq!(cold_plan.placements[0].section, TextSection::TextUnlikely);
        assert_eq!(cold_plan.placements[1].section, TextSection::TextUnlikely);
    }
}
