// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(OPT-CACHE-AFFINITY-PACK)

//! Wave Sigma Track 4 — Hot-Field Affinity Cache-Line Graph Partitioner
//! (`p1_cache_affinity_pack`).
//!
//! `@spec(OPT-CACHE-AFFINITY-PACK)`
//!
//! Deterministic co-access weighted graph partitioner and alignment-constrained
//! cache-line packer going beyond simple descending-alignment struct sorting:
//!
//!
//!   **False-Sharing Elimination (128-byte Isolation)**:
//!    Every `write_contended` field is isolated into a dedicated 128-byte
//!    cache-line bucket (`CachePadded<T>`, covering both 64-byte x86-64 spatial
//!    prefetch pairs and 128-byte ARM64 / Apple Silicon L1/L2 lines), placed
//!    first at 128-byte-aligned offsets with zero inter-bucket alignment waste.
//!
//!   **Co-Access Weighted Graph Partitioning (64-byte Affinity Lines)**:
//!    Non-contended fields that fit within a 64-byte cache line are partitioned
//!    via greedy highest-weight-first edge agglomeration (with deterministic
//!    lexicographic tie-breaking on canonical field-name pairs) subject to an
//!    exact 64-byte laid-out span budget. Within every bucket, fields are sorted
//!    by `(align DESC, size DESC, name ASC)` to minimize internal padding.
//!
//!   **Exact Before/After Telemetry**:
//!    Computes exact `cache_lines_touched_by_hot_edges` before vs after,
//!    weighted cross-line co-access traffic, `padding_bytes`, and
//!    `false_sharing_hazards_eliminated`.
//!
//! # Determinism & Hygiene Guarantees
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic ordered maps and sets (`BTreeMap` / `BTreeSet`)
//!
//!   Exact integer arithmetic only (zero floating-point types or literals)
//!
//!   Zero linear-scan lookups (`O(log n)` indexed lookups throughout)

use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Constants
// ============================================================================

/// Standard L1 data cache-line size in bytes (64B on x86-64 / ARM64).
pub const CACHE_LINE_BYTES: usize = 64;

/// Dedicated false-sharing isolation bucket size in bytes (128B covering
/// x86-64 adjacent-line spatial prefetch pairs and ARM64 / Apple Silicon).
pub const CONTENDED_ISOLATION_BYTES: usize = 128;

// ============================================================================
// Public Input Types
// ============================================================================

/// Field descriptor supplied to the cache-affinity graph partitioner.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AffinityField {
    pub name: String,
    pub size_bytes: usize,
    pub align_bytes: usize,
    pub write_contended: bool,
    pub hotness_weight: u64,
}

/// Undirected weighted co-access edge between two fields of the same struct.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CoAccessEdge {
    pub field_a: String,
    pub field_b: String,
    pub weight: u64,
}

// ============================================================================
// Public Output Types
// ============================================================================

/// Kind of physical cache bucket emitted by the partitioner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BucketKind {
    /// Dedicated 128-byte `CachePadded<T>` bucket isolating a write-contended field.
    ContendedIsolated128,
    /// 64-byte cache-line cluster of co-accessed non-contended fields.
    AffinityLine64,
    /// Non-contended field wider than 64 bytes placed in its own aligned span.
    OversizedSpan,
}

/// Concrete placement of one struct field in the packed layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacedAffinityField {
    pub name: String,
    pub offset_bytes: usize,
    pub size_bytes: usize,
    pub align_bytes: usize,
    pub effective_size_bytes: usize,
    pub effective_align_bytes: usize,
    pub write_contended: bool,
    pub cache_padded_wrapper: bool,
    pub hotness_weight: u64,
    pub bucket_id: usize,
    pub start_cache_line: usize,
    pub end_cache_line: usize,
}

/// Summary of one physical cache bucket in the packed struct layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheLineBucket {
    pub bucket_id: usize,
    pub kind: BucketKind,
    pub start_offset_bytes: usize,
    pub span_bytes: usize,
    pub used_payload_bytes: usize,
    pub internal_padding_bytes: usize,
    pub total_hotness_weight: u64,
    pub internal_edge_weight: u64,
    pub field_names: Vec<String>,
}

/// Complete deterministic report returned by [`pack_struct_by_cache_affinity`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffinityPackReport {
    pub struct_name: String,
    pub placed_fields: Vec<PlacedAffinityField>,
    pub field_index: BTreeMap<String, usize>,
    pub buckets: Vec<CacheLineBucket>,
    pub total_size_bytes: usize,
    pub struct_align_bytes: usize,
    pub padding_bytes: usize,
    pub baseline_size_bytes: usize,
    pub baseline_padding_bytes: usize,
    pub cache_lines_touched_by_hot_edges_before: u64,
    pub cache_lines_touched_by_hot_edges_after: u64,
    pub cross_line_edge_weight_before: u64,
    pub cross_line_edge_weight_after: u64,
    pub false_sharing_hazards_before: usize,
    pub false_sharing_hazards_after: usize,
    pub false_sharing_hazards_eliminated: usize,
    pub cache_padded_fields: BTreeSet<String>,
}

impl AffinityPackReport {
    /// Looks up a placed field by exact name in `O(log n)` time.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&PlacedAffinityField> {
        let &idx = self.field_index.get(name)?;
        self.placed_fields.get(idx)
    }

    /// Renders a deterministic `#[repr(C)]` Rust layout sketch showing bucket
    /// boundaries, `CachePadded<T>` isolation wrappers, and field byte offsets.
    ///
    /// By default (`explicit_cache_line_align_opt_in = false`), `#[repr(align(64))]`
    /// is never blindly emitted on single-writer structs; `#[repr(align(128))]` is
    /// emitted only when multi-core `write_contended` fields (`cache_padded_fields`)
    /// are present.
    #[must_use]
    pub fn render_rust_layout_sketch(&self) -> String {
        self.render_rust_layout_sketch_with_opt_in(false)
    }

    /// Renders a deterministic `#[repr(C)]` Rust layout sketch with an explicit
    /// multi-core contention / PGO opt-in gate for `#[repr(align(64))]`.
    #[must_use]
    pub fn render_rust_layout_sketch_with_opt_in(
        &self,
        explicit_cache_line_align_opt_in: bool,
    ) -> String {
        let mut out = String::new();
        out.push_str("#[repr(C)]\n");
        if !self.cache_padded_fields.is_empty()
            && self.struct_align_bytes >= CONTENDED_ISOLATION_BYTES
        {
            out.push_str("#[repr(align(128))]\n");
        } else if explicit_cache_line_align_opt_in
            && self.struct_align_bytes >= CACHE_LINE_BYTES
        {
            out.push_str("#[repr(align(64))]\n");
        }
        out.push_str("pub struct ");
        out.push_str(&self.struct_name);
        out.push_str(" {\n");
        for bucket in &self.buckets {
            out.push_str("    // bucket ");
            out.push_str(&bucket.bucket_id.to_string());
            out.push_str(" (");
            let label = match bucket.kind {
                BucketKind::ContendedIsolated128 => "ContendedIsolated128",
                BucketKind::AffinityLine64 => "AffinityLine64",
                BucketKind::OversizedSpan => "OversizedSpan",
            };
            out.push_str(label);
            out.push_str(", offset=");
            out.push_str(&bucket.start_offset_bytes.to_string());
            out.push_str("B, span=");
            out.push_str(&bucket.span_bytes.to_string());
            out.push_str("B)\n");
            for fname in &bucket.field_names {
                if let Some(pf) = self.field(fname) {
                    out.push_str("    pub ");
                    out.push_str(&pf.name);
                    out.push_str(": ");
                    if pf.cache_padded_wrapper {
                        out.push_str("CachePadded<[u8; ");
                        out.push_str(&pf.size_bytes.to_string());
                        out.push_str("]>");
                    } else {
                        out.push_str("[u8; ");
                        out.push_str(&pf.size_bytes.to_string());
                        out.push(']');
                    }
                    out.push_str(", // @");
                    out.push_str(&pf.offset_bytes.to_string());
                    out.push_str("B line=");
                    out.push_str(&pf.start_cache_line.to_string());
                    out.push('\n');
                }
            }
        }
        out.push_str("}\n");
        out
    }
}

// ============================================================================
// Pure Arithmetic & Layout Helpers
// ============================================================================

/// Rounds `value` upward to the next multiple of `align` (treating `align <= 1`
/// as byte alignment 1).
#[must_use]
pub const fn align_up(value: usize, align: usize) -> usize {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Returns the inclusive `(start_granule, end_granule)` covered by `[offset, offset + size)`.
#[must_use]
const fn granule_span(offset: usize, size: usize, granule_bytes: usize) -> (usize, usize) {
    let start = offset / granule_bytes;
    if size == 0 {
        (start, start)
    } else {
        let end = offset.saturating_add(size - 1) / granule_bytes;
        (start, end)
    }
}

/// Counts distinct granules in the union of two closed intervals `[a.0..=a.1]` and `[b.0..=b.1]`.
#[must_use]
const fn distinct_granules_for_pair(a: (usize, usize), b: (usize, usize)) -> usize {
    let len_a = a.1 - a.0 + 1;
    let len_b = b.1 - b.0 + 1;
    let overlap_start = if a.0 > b.0 { a.0 } else { b.0 };
    let overlap_end = if a.1 < b.1 { a.1 } else { b.1 };
    let overlap = if overlap_start <= overlap_end {
        overlap_end - overlap_start + 1
    } else {
        0
    };
    len_a + len_b - overlap
}

/// Returns `true` when two closed intervals `[a.0..=a.1]` and `[b.0..=b.1]` intersect.
#[must_use]
const fn intervals_overlap(a: (usize, usize), b: (usize, usize)) -> bool {
    let start = if a.0 > b.0 { a.0 } else { b.0 };
    let end = if a.1 < b.1 { a.1 } else { b.1 };
    start <= end
}

/// Internal simulation result for a candidate set of fields inside a 64-byte bucket.
struct SimulatedBucket {
    ordered_names: Vec<String>,
    relative_offsets: Vec<(String, usize)>,
    used_span_bytes: usize,
    payload_bytes: usize,
    internal_padding_bytes: usize,
    max_align_bytes: usize,
}

/// Simulates placing `member_names` into a single bucket sorted by
/// `(align DESC, size DESC, name ASC)` to minimize internal alignment padding.
fn simulate_bucket_layout(
    member_names: &[String],
    field_map: &BTreeMap<String, AffinityField>,
) -> SimulatedBucket {
    let mut members: Vec<&AffinityField> = Vec::with_capacity(member_names.len());
    for name in member_names {
        if let Some(f) = field_map.get(name) {
            members.push(f);
        }
    }
    members.sort_by(|a, b| {
        let a_align = a.align_bytes.max(1);
        let b_align = b.align_bytes.max(1);
        (Reverse(a_align), Reverse(a.size_bytes), a.name.as_str()).cmp(&(
            Reverse(b_align),
            Reverse(b.size_bytes),
            b.name.as_str(),
        ))
    });

    let mut cursor: usize = 0;
    let mut payload_bytes: usize = 0;
    let mut max_align_bytes: usize = 1;
    let mut ordered_names: Vec<String> = Vec::with_capacity(members.len());
    let mut relative_offsets: Vec<(String, usize)> = Vec::with_capacity(members.len());

    for f in members {
        let align = f.align_bytes.max(1);
        let aligned_off = align_up(cursor, align);
        ordered_names.push(f.name.clone());
        relative_offsets.push((f.name.clone(), aligned_off));
        cursor = aligned_off.saturating_add(f.size_bytes);
        payload_bytes = payload_bytes.saturating_add(f.size_bytes);
        if align > max_align_bytes {
            max_align_bytes = align;
        }
    }

    let internal_padding_bytes = cursor.saturating_sub(payload_bytes);
    SimulatedBucket {
        ordered_names,
        relative_offsets,
        used_span_bytes: cursor,
        payload_bytes,
        internal_padding_bytes,
        max_align_bytes,
    }
}

/// Normalizes undirected co-access edges into canonical `(min_name, max_name) -> weight`
/// entries, ignoring self-edges, zero-weight edges, and edges referencing unknown fields.
fn normalize_edges(
    edges: &[CoAccessEdge],
    field_map: &BTreeMap<String, AffinityField>,
) -> BTreeMap<(String, String), u64> {
    let mut normalized: BTreeMap<(String, String), u64> = BTreeMap::new();
    for edge in edges {
        if edge.weight == 0 || edge.field_a == edge.field_b {
            continue;
        }
        if !field_map.contains_key(&edge.field_a) || !field_map.contains_key(&edge.field_b) {
            continue;
        }
        let key = if edge.field_a < edge.field_b {
            (edge.field_a.clone(), edge.field_b.clone())
        } else {
            (edge.field_b.clone(), edge.field_a.clone())
        };
        let entry = normalized.entry(key).or_insert(0);
        *entry = entry.saturating_add(edge.weight);
    }
    normalized
}

/// Computes `(cache_lines_touched_by_hot_edges, cross_line_edge_weight)` for a
/// concrete `name -> (offset_bytes, size_bytes)` placement map.
fn evaluate_hot_edge_cache_lines(
    spans: &BTreeMap<String, (usize, usize)>,
    normalized_edges: &BTreeMap<(String, String), u64>,
) -> (u64, u64) {
    let mut total_lines: u64 = 0;
    let mut cross_line_weight: u64 = 0;
    for ((a, b), &weight) in normalized_edges {
        if let (Some(&(off_a, sz_a)), Some(&(off_b, sz_b))) = (spans.get(a), spans.get(b)) {
            let lines_a = granule_span(off_a, sz_a, CACHE_LINE_BYTES);
            let lines_b = granule_span(off_b, sz_b, CACHE_LINE_BYTES);
            let distinct = distinct_granules_for_pair(lines_a, lines_b);
            total_lines = total_lines.saturating_add(distinct as u64);
            if distinct > 1 {
                cross_line_weight = cross_line_weight.saturating_add(weight);
            }
        }
    }
    (total_lines, cross_line_weight)
}

/// Counts unordered pairs of distinct fields `{u, v}` where at least one field
/// is `write_contended` and their 128-byte coherence granules overlap.
fn count_false_sharing_hazards(
    spans: &BTreeMap<String, (usize, usize)>,
    field_map: &BTreeMap<String, AffinityField>,
) -> usize {
    let entries: Vec<(&String, (usize, usize), bool)> = spans
        .iter()
        .filter_map(|(name, &(off, sz))| {
            let f = field_map.get(name)?;
            let g = granule_span(off, sz, CONTENDED_ISOLATION_BYTES);
            Some((name, g, f.write_contended))
        })
        .collect();

    let mut hazards: usize = 0;
    for i in 0..entries.len() {
        let (_, g_i, contended_i) = entries[i];
        for entry_j in entries.iter().skip(i + 1) {
            let (_, g_j, contended_j) = *entry_j;
            if (contended_i || contended_j) && intervals_overlap(g_i, g_j) {
                hazards = hazards.saturating_add(1);
            }
        }
    }
    hazards
}

/// Computes the total internal co-access edge weight among `member_names`.
fn compute_internal_edge_weight(
    member_names: &[String],
    normalized_edges: &BTreeMap<(String, String), u64>,
) -> u64 {
    let member_set: BTreeSet<&str> = member_names.iter().map(String::as_str).collect();
    let mut sum: u64 = 0;
    for ((a, b), &w) in normalized_edges {
        if member_set.contains(a.as_str()) && member_set.contains(b.as_str()) {
            sum = sum.saturating_add(w);
        }
    }
    sum
}

/// Sums `hotness_weight` across all fields in `member_names`.
fn compute_cluster_hotness(
    member_names: &[String],
    field_map: &BTreeMap<String, AffinityField>,
) -> u64 {
    let mut sum: u64 = 0;
    for name in member_names {
        if let Some(f) = field_map.get(name) {
            sum = sum.saturating_add(f.hotness_weight);
        }
    }
    sum
}

// ============================================================================
// Core Cache-Affinity Graph Partitioner & Packer
// ============================================================================

/// Partitions and packs a struct's fields by co-access graph affinity and
/// false-sharing isolation constraints.
///
/// Guarantees:
///
///   Every `write_contended` field is isolated into its own 128-byte aligned
///   `CachePadded<T>` bucket (`BucketKind::ContendedIsolated128`).
///
///   Co-accessed non-contended fields (size <= 64B) are greedily clustered in
///   strict `(weight DESC, field_a ASC, field_b ASC)` order into shared 64-byte
///   cache lines without exceeding 64 bytes.
///
///   Fields within every 64-byte bucket are ordered by `(align DESC, size DESC,
///   name ASC)` to minimize internal alignment padding.
///
///   Packed layout, buckets, and post-pack metrics are strictly invariant across
///   arbitrary permutations of `fields` and `edges`.
#[must_use]
pub fn pack_struct_by_cache_affinity(
    struct_name: &str,
    fields: &[AffinityField],
    edges: &[CoAccessEdge],
) -> AffinityPackReport {
    // 1. Deduplicate fields into canonical BTreeMap and compute declaration-order baseline.
    let mut field_map: BTreeMap<String, AffinityField> = BTreeMap::new();
    let mut baseline_spans: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut baseline_cursor: usize = 0;
    let mut baseline_payload: usize = 0;
    let mut baseline_max_align: usize = 1;

    for field in fields {
        if field_map.contains_key(&field.name) {
            continue;
        }
        let align = field.align_bytes.max(1);
        let aligned_off = align_up(baseline_cursor, align);
        baseline_spans.insert(field.name.clone(), (aligned_off, field.size_bytes));
        baseline_cursor = aligned_off.saturating_add(field.size_bytes);
        baseline_payload = baseline_payload.saturating_add(field.size_bytes);
        if align > baseline_max_align {
            baseline_max_align = align;
        }
        field_map.insert(field.name.clone(), field.clone());
    }

    let baseline_size_bytes = if field_map.is_empty() {
        0
    } else {
        align_up(baseline_cursor, baseline_max_align)
    };
    let baseline_padding_bytes = baseline_size_bytes.saturating_sub(baseline_payload);

    let normalized_edges = normalize_edges(edges, &field_map);
    let (cache_lines_touched_by_hot_edges_before, cross_line_edge_weight_before) =
        evaluate_hot_edge_cache_lines(&baseline_spans, &normalized_edges);
    let false_sharing_hazards_before = count_false_sharing_hazards(&baseline_spans, &field_map);

    if field_map.is_empty() {
        return AffinityPackReport {
            struct_name: struct_name.to_string(),
            placed_fields: Vec::new(),
            field_index: BTreeMap::new(),
            buckets: Vec::new(),
            total_size_bytes: 0,
            struct_align_bytes: 1,
            padding_bytes: 0,
            baseline_size_bytes: 0,
            baseline_padding_bytes: 0,
            cache_lines_touched_by_hot_edges_before: 0,
            cache_lines_touched_by_hot_edges_after: 0,
            cross_line_edge_weight_before: 0,
            cross_line_edge_weight_after: 0,
            false_sharing_hazards_before: 0,
            false_sharing_hazards_after: 0,
            false_sharing_hazards_eliminated: 0,
            cache_padded_fields: BTreeSet::new(),
        };
    }

    // 2. Partition fields into three disjoint classes:
    //    (a) write_contended -> dedicated 128B CachePadded<T> buckets
    //    (b) non-contended & size_bytes > 64 -> dedicated OversizedSpan buckets
    //    (c) non-contended & size_bytes <= 64 -> 64B affinity graph partitioning pool
    let mut contended_fields: Vec<&AffinityField> = Vec::new();
    let mut oversized_fields: Vec<&AffinityField> = Vec::new();
    let mut pool_names: Vec<String> = Vec::new();

    for field in field_map.values() {
        if field.write_contended {
            contended_fields.push(field);
        } else if field.size_bytes > CACHE_LINE_BYTES {
            oversized_fields.push(field);
        } else {
            pool_names.push(field.name.clone());
        }
    }

    // Deterministic ordering for contended and oversized classes.
    contended_fields.sort_by(|a, b| {
        (
            Reverse(a.hotness_weight),
            Reverse(a.align_bytes.max(1)),
            Reverse(a.size_bytes),
            a.name.as_str(),
        )
            .cmp(&(
                Reverse(b.hotness_weight),
                Reverse(b.align_bytes.max(1)),
                Reverse(b.size_bytes),
                b.name.as_str(),
            ))
    });
    oversized_fields.sort_by(|a, b| {
        (
            Reverse(a.hotness_weight),
            Reverse(a.align_bytes.max(1)),
            Reverse(a.size_bytes),
            a.name.as_str(),
        )
            .cmp(&(
                Reverse(b.hotness_weight),
                Reverse(b.align_bytes.max(1)),
                Reverse(b.size_bytes),
                b.name.as_str(),
            ))
    });

    // 3. Phase 1: Edge-driven greedy agglomerative clustering for 64B pool.
    //    Initialize each pool field as a singleton cluster keyed by canonical alphabetical index.
    let mut cluster_of: BTreeMap<String, usize> = BTreeMap::new();
    let mut clusters: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (idx, name) in pool_names.iter().enumerate() {
        cluster_of.insert(name.clone(), idx);
        clusters.insert(idx, vec![name.clone()]);
    }

    // Collect edges strictly within the 64B pool and sort by (weight DESC, field_a ASC, field_b ASC).
    let mut pool_edges: Vec<(u64, String, String)> = Vec::new();
    for ((a, b), &w) in &normalized_edges {
        if cluster_of.contains_key(a) && cluster_of.contains_key(b) {
            pool_edges.push((w, a.clone(), b.clone()));
        }
    }
    pool_edges.sort_by(|x, y| {
        (Reverse(x.0), x.1.as_str(), x.2.as_str()).cmp(&(Reverse(y.0), y.1.as_str(), y.2.as_str()))
    });

    for (_weight, a, b) in pool_edges {
        let Some(&ca) = cluster_of.get(&a) else {
            continue;
        };
        let Some(&cb) = cluster_of.get(&b) else {
            continue;
        };
        if ca == cb {
            continue;
        }
        let (keep, drop_id) = if ca < cb { (ca, cb) } else { (cb, ca) };
        let Some(members_keep) = clusters.get(&keep) else {
            continue;
        };
        let Some(members_drop) = clusters.get(&drop_id) else {
            continue;
        };
        let mut candidate: Vec<String> =
            Vec::with_capacity(members_keep.len() + members_drop.len());
        candidate.extend(members_keep.iter().cloned());
        candidate.extend(members_drop.iter().cloned());

        let sim = simulate_bucket_layout(&candidate, &field_map);
        if sim.used_span_bytes <= CACHE_LINE_BYTES
            && let Some(removed) = clusters.remove(&drop_id)
        {
            for m in &removed {
                cluster_of.insert(m.clone(), keep);
            }
            if let Some(target) = clusters.get_mut(&keep) {
                target.extend(removed);
            }
        }
    }

    // 4. Phase 2: Affinity-preserving deterministic bin packing of residual clusters.
    //    Order clusters by (internal_edge_weight DESC, hotness DESC, span DESC, canonical_name ASC)
    //    and pack smaller compatible clusters into existing 64B buckets when they fit <= 64B.
    let mut raw_clusters: Vec<(u64, u64, usize, String, Vec<String>)> = Vec::new();
    for members in clusters.into_values() {
        let sim = simulate_bucket_layout(&members, &field_map);
        let edge_w = compute_internal_edge_weight(&sim.ordered_names, &normalized_edges);
        let hot_w = compute_cluster_hotness(&sim.ordered_names, &field_map);
        let first_name = sim.ordered_names.first().cloned().unwrap_or_default();
        raw_clusters.push((
            edge_w,
            hot_w,
            sim.used_span_bytes,
            first_name,
            sim.ordered_names,
        ));
    }
    raw_clusters.sort_by(|x, y| {
        (Reverse(x.0), Reverse(x.1), Reverse(x.2), x.3.as_str()).cmp(&(
            Reverse(y.0),
            Reverse(y.1),
            Reverse(y.2),
            y.3.as_str(),
        ))
    });

    let mut packed_affinity_clusters: Vec<Vec<String>> = Vec::new();
    for (_edge_w, _hot_w, _span, _first, incoming) in raw_clusters {
        let mut placed_into: Option<usize> = None;
        let mut best_slack: usize = usize::MAX;
        for (idx, existing) in packed_affinity_clusters.iter().enumerate() {
            let mut candidate: Vec<String> = Vec::with_capacity(existing.len() + incoming.len());
            candidate.extend(existing.iter().cloned());
            candidate.extend(incoming.iter().cloned());
            let sim = simulate_bucket_layout(&candidate, &field_map);
            if sim.used_span_bytes <= CACHE_LINE_BYTES {
                let slack = CACHE_LINE_BYTES - sim.used_span_bytes;
                if slack < best_slack {
                    best_slack = slack;
                    placed_into = Some(idx);
                }
            }
        }
        if let Some(target_idx) = placed_into {
            packed_affinity_clusters[target_idx].extend(incoming);
        } else {
            packed_affinity_clusters.push(incoming);
        }
    }

    // Final deterministic ordering of 64B affinity buckets by hotness & affinity weight.
    let mut finalized_affinity: Vec<(u64, u64, String, SimulatedBucket)> = Vec::new();
    for members in packed_affinity_clusters {
        let sim = simulate_bucket_layout(&members, &field_map);
        let hot_w = compute_cluster_hotness(&sim.ordered_names, &field_map);
        let edge_w = compute_internal_edge_weight(&sim.ordered_names, &normalized_edges);
        let first_name = sim.ordered_names.first().cloned().unwrap_or_default();
        finalized_affinity.push((hot_w, edge_w, first_name, sim));
    }
    finalized_affinity.sort_by(|x, y| {
        (Reverse(x.0), Reverse(x.1), x.2.as_str()).cmp(&(Reverse(y.0), Reverse(y.1), y.2.as_str()))
    });

    // 5. Materialize physical byte offsets across all buckets:
    //    (a) ContendedIsolated128 buckets first (offset 0, 128, 256, ... -> zero alignment waste)
    //    (b) AffinityLine64 buckets next (each starting on a 64B cache-line boundary)
    //    (c) OversizedSpan buckets last (aligned to max(field_align, 64B))
    let total_bucket_count =
        contended_fields.len() + finalized_affinity.len() + oversized_fields.len();

    let mut placed_fields: Vec<PlacedAffinityField> = Vec::with_capacity(field_map.len());
    let mut field_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut buckets: Vec<CacheLineBucket> = Vec::with_capacity(total_bucket_count);
    let mut cache_padded_fields: BTreeSet<String> = BTreeSet::new();
    let mut packed_spans: BTreeMap<String, (usize, usize)> = BTreeMap::new();

    let mut cursor: usize = 0;
    let mut struct_align_bytes: usize = 1;
    let mut total_raw_payload_bytes: usize = 0;

    // (a) ContendedIsolated128 buckets
    for field in contended_fields {
        let bucket_id = buckets.len();
        let eff_align = field.align_bytes.max(CONTENDED_ISOLATION_BYTES);
        let start_offset = align_up(cursor, eff_align);
        let eff_size = if field.size_bytes == 0 {
            CONTENDED_ISOLATION_BYTES
        } else {
            align_up(field.size_bytes, eff_align).max(CONTENDED_ISOLATION_BYTES)
        };
        let (start_line, end_line) = granule_span(start_offset, eff_size, CACHE_LINE_BYTES);

        let pf_idx = placed_fields.len();
        field_index.insert(field.name.clone(), pf_idx);
        cache_padded_fields.insert(field.name.clone());
        packed_spans.insert(field.name.clone(), (start_offset, eff_size));
        placed_fields.push(PlacedAffinityField {
            name: field.name.clone(),
            offset_bytes: start_offset,
            size_bytes: field.size_bytes,
            align_bytes: field.align_bytes.max(1),
            effective_size_bytes: eff_size,
            effective_align_bytes: eff_align,
            write_contended: true,
            cache_padded_wrapper: true,
            hotness_weight: field.hotness_weight,
            bucket_id,
            start_cache_line: start_line,
            end_cache_line: end_line,
        });

        buckets.push(CacheLineBucket {
            bucket_id,
            kind: BucketKind::ContendedIsolated128,
            start_offset_bytes: start_offset,
            span_bytes: eff_size,
            used_payload_bytes: field.size_bytes,
            internal_padding_bytes: eff_size.saturating_sub(field.size_bytes),
            total_hotness_weight: field.hotness_weight,
            internal_edge_weight: 0,
            field_names: vec![field.name.clone()],
        });

        cursor = start_offset.saturating_add(eff_size);
        total_raw_payload_bytes = total_raw_payload_bytes.saturating_add(field.size_bytes);
        if eff_align > struct_align_bytes {
            struct_align_bytes = eff_align;
        }
    }

    // (b) AffinityLine64 buckets
    let enforce_64b_struct_align = total_bucket_count > 1;
    for (hot_w, edge_w, _first_name, sim) in finalized_affinity {
        let bucket_id = buckets.len();
        let bucket_align = if bucket_id == 0 && !enforce_64b_struct_align {
            sim.max_align_bytes.max(1)
        } else {
            sim.max_align_bytes.max(CACHE_LINE_BYTES)
        };
        let start_offset = align_up(cursor, bucket_align);

        for (fname, rel_off) in &sim.relative_offsets {
            if let Some(f) = field_map.get(fname) {
                let abs_off = start_offset.saturating_add(*rel_off);
                let (start_line, end_line) = granule_span(abs_off, f.size_bytes, CACHE_LINE_BYTES);
                let pf_idx = placed_fields.len();
                field_index.insert(f.name.clone(), pf_idx);
                packed_spans.insert(f.name.clone(), (abs_off, f.size_bytes));
                placed_fields.push(PlacedAffinityField {
                    name: f.name.clone(),
                    offset_bytes: abs_off,
                    size_bytes: f.size_bytes,
                    align_bytes: f.align_bytes.max(1),
                    effective_size_bytes: f.size_bytes,
                    effective_align_bytes: f.align_bytes.max(1),
                    write_contended: false,
                    cache_padded_wrapper: false,
                    hotness_weight: f.hotness_weight,
                    bucket_id,
                    start_cache_line: start_line,
                    end_cache_line: end_line,
                });
                total_raw_payload_bytes = total_raw_payload_bytes.saturating_add(f.size_bytes);
            }
        }

        buckets.push(CacheLineBucket {
            bucket_id,
            kind: BucketKind::AffinityLine64,
            start_offset_bytes: start_offset,
            span_bytes: sim.used_span_bytes,
            used_payload_bytes: sim.payload_bytes,
            internal_padding_bytes: sim.internal_padding_bytes,
            total_hotness_weight: hot_w,
            internal_edge_weight: edge_w,
            field_names: sim.ordered_names,
        });

        cursor = start_offset.saturating_add(sim.used_span_bytes);
        if bucket_align > struct_align_bytes {
            struct_align_bytes = bucket_align;
        }
    }

    // (c) OversizedSpan buckets
    for field in oversized_fields {
        let bucket_id = buckets.len();
        let eff_align = if bucket_id == 0 && total_bucket_count == 1 {
            field.align_bytes.max(1)
        } else {
            field.align_bytes.max(CACHE_LINE_BYTES)
        };
        let start_offset = align_up(cursor, eff_align);
        let (start_line, end_line) = granule_span(start_offset, field.size_bytes, CACHE_LINE_BYTES);

        let pf_idx = placed_fields.len();
        field_index.insert(field.name.clone(), pf_idx);
        packed_spans.insert(field.name.clone(), (start_offset, field.size_bytes));
        placed_fields.push(PlacedAffinityField {
            name: field.name.clone(),
            offset_bytes: start_offset,
            size_bytes: field.size_bytes,
            align_bytes: field.align_bytes.max(1),
            effective_size_bytes: field.size_bytes,
            effective_align_bytes: field.align_bytes.max(1),
            write_contended: false,
            cache_padded_wrapper: false,
            hotness_weight: field.hotness_weight,
            bucket_id,
            start_cache_line: start_line,
            end_cache_line: end_line,
        });

        buckets.push(CacheLineBucket {
            bucket_id,
            kind: BucketKind::OversizedSpan,
            start_offset_bytes: start_offset,
            span_bytes: field.size_bytes,
            used_payload_bytes: field.size_bytes,
            internal_padding_bytes: 0,
            total_hotness_weight: field.hotness_weight,
            internal_edge_weight: 0,
            field_names: vec![field.name.clone()],
        });

        cursor = start_offset.saturating_add(field.size_bytes);
        total_raw_payload_bytes = total_raw_payload_bytes.saturating_add(field.size_bytes);
        if eff_align > struct_align_bytes {
            struct_align_bytes = eff_align;
        }
    }

    let total_size_bytes = align_up(cursor, struct_align_bytes);
    let padding_bytes = total_size_bytes.saturating_sub(total_raw_payload_bytes);

    let (cache_lines_touched_by_hot_edges_after, cross_line_edge_weight_after) =
        evaluate_hot_edge_cache_lines(&packed_spans, &normalized_edges);
    let false_sharing_hazards_after = count_false_sharing_hazards(&packed_spans, &field_map);
    let false_sharing_hazards_eliminated =
        false_sharing_hazards_before.saturating_sub(false_sharing_hazards_after);

    AffinityPackReport {
        struct_name: struct_name.to_string(),
        placed_fields,
        field_index,
        buckets,
        total_size_bytes,
        struct_align_bytes,
        padding_bytes,
        baseline_size_bytes,
        baseline_padding_bytes,
        cache_lines_touched_by_hot_edges_before,
        cache_lines_touched_by_hot_edges_after,
        cross_line_edge_weight_before,
        cross_line_edge_weight_after,
        false_sharing_hazards_before,
        false_sharing_hazards_after,
        false_sharing_hazards_eliminated,
        cache_padded_fields,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_field(
        name: &str,
        size_bytes: usize,
        align_bytes: usize,
        write_contended: bool,
        hotness_weight: u64,
    ) -> AffinityField {
        AffinityField {
            name: name.to_string(),
            size_bytes,
            align_bytes,
            write_contended,
            hotness_weight,
        }
    }

    fn mk_edge(a: &str, b: &str, weight: u64) -> CoAccessEdge {
        CoAccessEdge {
            field_a: a.to_string(),
            field_b: b.to_string(),
            weight,
        }
    }

    #[test]
    fn test_co_accessed_hot_fields_land_in_same_64b_line() {
        let fields = vec![
            mk_field("hot_a", 8, 8, false, 1_000),
            mk_field("cold_blob_1", 56, 8, false, 1),
            mk_field("cold_blob_2", 56, 8, false, 1),
            mk_field("hot_b", 8, 8, false, 1_000),
        ];
        let edges = vec![mk_edge("hot_a", "hot_b", 5_000)];

        let report = pack_struct_by_cache_affinity("OrderBook", &fields, &edges);

        let pa = report.field("hot_a").expect("hot_a placed");
        let pb = report.field("hot_b").expect("hot_b placed");
        assert_eq!(pa.start_cache_line, pb.start_cache_line);
        assert_eq!(pa.end_cache_line, pa.start_cache_line);
        assert_eq!(pb.end_cache_line, pb.start_cache_line);
        assert_eq!(pa.bucket_id, pb.bucket_id);
        assert_eq!(report.cache_lines_touched_by_hot_edges_before, 2);
        assert_eq!(report.cache_lines_touched_by_hot_edges_after, 1);
        assert_eq!(report.cross_line_edge_weight_before, 5_000);
        assert_eq!(report.cross_line_edge_weight_after, 0);
    }

    #[test]
    fn test_contended_atomics_isolated_to_separate_128b_lines() {
        let fields = vec![
            mk_field("rx_atomic", 8, 8, true, 900),
            mk_field("tx_atomic", 8, 8, true, 850),
            mk_field("hot_head", 8, 8, false, 1_200),
            mk_field("hot_tail", 8, 8, false, 1_200),
        ];
        let edges = vec![mk_edge("hot_head", "hot_tail", 4_000)];

        let report = pack_struct_by_cache_affinity("RingChannel", &fields, &edges);

        let rx = report.field("rx_atomic").expect("rx_atomic placed");
        let tx = report.field("tx_atomic").expect("tx_atomic placed");
        let head = report.field("hot_head").expect("hot_head placed");
        let tail = report.field("hot_tail").expect("hot_tail placed");

        assert!(rx.cache_padded_wrapper);
        assert!(tx.cache_padded_wrapper);
        assert_eq!(rx.offset_bytes % CONTENDED_ISOLATION_BYTES, 0);
        assert_eq!(tx.offset_bytes % CONTENDED_ISOLATION_BYTES, 0);
        assert_ne!(
            rx.offset_bytes / CONTENDED_ISOLATION_BYTES,
            tx.offset_bytes / CONTENDED_ISOLATION_BYTES
        );
        assert_ne!(
            rx.offset_bytes / CONTENDED_ISOLATION_BYTES,
            head.offset_bytes / CONTENDED_ISOLATION_BYTES
        );
        assert_ne!(
            tx.offset_bytes / CONTENDED_ISOLATION_BYTES,
            head.offset_bytes / CONTENDED_ISOLATION_BYTES
        );
        assert_eq!(head.start_cache_line, tail.start_cache_line);
        assert_eq!(report.false_sharing_hazards_before, 5);
        assert_eq!(report.false_sharing_hazards_after, 0);
        assert_eq!(report.false_sharing_hazards_eliminated, 5);
        assert!(report.cache_padded_fields.contains("rx_atomic"));
        assert!(report.cache_padded_fields.contains("tx_atomic"));
        assert_eq!(report.cache_padded_fields.len(), 2);
    }

    #[test]
    fn test_within_bucket_sort_minimizes_internal_padding() {
        let fields = vec![
            mk_field("flag_a", 1, 1, false, 500),
            mk_field("ptr_x", 8, 8, false, 500),
            mk_field("flag_b", 1, 1, false, 500),
            mk_field("count_y", 4, 4, false, 500),
            mk_field("tag_z", 2, 2, false, 500),
        ];
        let edges = vec![
            mk_edge("flag_a", "ptr_x", 300),
            mk_edge("ptr_x", "flag_b", 300),
            mk_edge("flag_b", "count_y", 300),
            mk_edge("count_y", "tag_z", 300),
        ];

        let report = pack_struct_by_cache_affinity("CompactHeader", &fields, &edges);

        assert_eq!(report.buckets.len(), 1);
        assert_eq!(
            report.buckets[0].field_names,
            vec![
                "ptr_x".to_string(),
                "count_y".to_string(),
                "tag_z".to_string(),
                "flag_a".to_string(),
                "flag_b".to_string(),
            ]
        );
        assert_eq!(report.buckets[0].internal_padding_bytes, 0);
        assert_eq!(report.total_size_bytes, 16);
        assert_eq!(report.padding_bytes, 0);
        assert!(report.padding_bytes < report.baseline_padding_bytes);
    }

    #[test]
    fn test_greedy_highest_weight_edge_wins_under_64b_budget() {
        let fields = vec![
            mk_field("a", 32, 8, false, 400),
            mk_field("b", 32, 8, false, 400),
            mk_field("c", 32, 8, false, 400),
        ];
        let edges = vec![mk_edge("a", "b", 100), mk_edge("a", "c", 500)];

        let report = pack_struct_by_cache_affinity("TightBudget", &fields, &edges);

        let pa = report.field("a").expect("a placed");
        let pb = report.field("b").expect("b placed");
        let pc = report.field("c").expect("c placed");

        assert_eq!(pa.start_cache_line, pc.start_cache_line);
        assert_ne!(pa.start_cache_line, pb.start_cache_line);
        for bucket in &report.buckets {
            if bucket.kind == BucketKind::AffinityLine64 {
                assert!(bucket.span_bytes <= CACHE_LINE_BYTES);
            }
        }
        assert_eq!(report.cross_line_edge_weight_after, 100);
    }

    #[test]
    fn test_deterministic_tie_breaking_by_field_name() {
        let fields = vec![
            mk_field("gamma", 32, 8, false, 300),
            mk_field("alpha", 32, 8, false, 300),
            mk_field("beta", 32, 8, false, 300),
        ];
        let edges = vec![
            mk_edge("gamma", "alpha", 250),
            mk_edge("alpha", "beta", 250),
        ];

        let report = pack_struct_by_cache_affinity("TieBreak", &fields, &edges);

        let p_alpha = report.field("alpha").expect("alpha placed");
        let p_beta = report.field("beta").expect("beta placed");
        let p_gamma = report.field("gamma").expect("gamma placed");

        assert_eq!(p_alpha.start_cache_line, p_beta.start_cache_line);
        assert_ne!(p_alpha.start_cache_line, p_gamma.start_cache_line);
    }

    #[test]
    fn test_determinism_across_input_permutations() {
        let base_fields = vec![
            mk_field("seq_atomic", 8, 8, true, 700),
            mk_field("err_atomic", 8, 8, true, 650),
            mk_field("hot_k", 16, 8, false, 1_500),
            mk_field("hot_v", 16, 8, false, 1_500),
            mk_field("hot_ts", 8, 8, false, 1_200),
            mk_field("warm_flag", 4, 4, false, 400),
            mk_field("cold_meta", 32, 8, false, 10),
            mk_field("cold_pad", 32, 8, false, 5),
            mk_field("huge_buf", 96, 8, false, 20),
        ];
        let base_edges = vec![
            mk_edge("hot_k", "hot_v", 900),
            mk_edge("hot_v", "hot_ts", 700),
            mk_edge("hot_ts", "warm_flag", 300),
            mk_edge("cold_meta", "cold_pad", 50),
        ];

        let r0 = pack_struct_by_cache_affinity("EngineState", &base_fields, &base_edges);

        // Permutation 1: reversed fields + reversed edges with swapped endpoints.
        let mut perm_fields_1 = base_fields.clone();
        perm_fields_1.reverse();
        let perm_edges_1: Vec<CoAccessEdge> = base_edges
            .iter()
            .rev()
            .map(|e| mk_edge(&e.field_b, &e.field_a, e.weight))
            .collect();
        let r1 = pack_struct_by_cache_affinity("EngineState", &perm_fields_1, &perm_edges_1);

        // Permutation 2: rotated fields + split duplicate edges summing to same weights.
        let mut perm_fields_2 = base_fields.clone();
        perm_fields_2.rotate_left(4);
        let perm_edges_2 = vec![
            mk_edge("warm_flag", "hot_ts", 100),
            mk_edge("hot_v", "hot_k", 400),
            mk_edge("hot_ts", "warm_flag", 200),
            mk_edge("cold_pad", "cold_meta", 50),
            mk_edge("hot_k", "hot_v", 500),
            mk_edge("hot_ts", "hot_v", 700),
        ];
        let r2 = pack_struct_by_cache_affinity("EngineState", &perm_fields_2, &perm_edges_2);

        for other in [&r1, &r2] {
            assert_eq!(r0.placed_fields, other.placed_fields);
            assert_eq!(r0.buckets, other.buckets);
            assert_eq!(r0.total_size_bytes, other.total_size_bytes);
            assert_eq!(r0.struct_align_bytes, other.struct_align_bytes);
            assert_eq!(r0.padding_bytes, other.padding_bytes);
            assert_eq!(
                r0.cache_lines_touched_by_hot_edges_after,
                other.cache_lines_touched_by_hot_edges_after
            );
            assert_eq!(
                r0.cross_line_edge_weight_after,
                other.cross_line_edge_weight_after
            );
            assert_eq!(
                r0.false_sharing_hazards_after,
                other.false_sharing_hazards_after
            );
            assert_eq!(r0.cache_padded_fields, other.cache_padded_fields);
        }
    }

    #[test]
    fn test_empty_zst_oversized_and_ignored_edges() {
        let empty = pack_struct_by_cache_affinity("Empty", &[], &[]);
        assert_eq!(empty.total_size_bytes, 0);
        assert_eq!(empty.padding_bytes, 0);
        assert!(empty.buckets.is_empty());

        let fields = vec![
            mk_field("marker", 0, 1, false, 10),
            mk_field("payload", 80, 16, false, 50),
            mk_field("small", 8, 8, false, 100),
        ];
        let edges = vec![
            mk_edge("small", "small", 999),
            mk_edge("small", "nonexistent", 999),
            mk_edge("small", "payload", 0),
        ];
        let report = pack_struct_by_cache_affinity("Mixed", &fields, &edges);
        assert_eq!(report.placed_fields.len(), 3);
        assert_eq!(report.cache_lines_touched_by_hot_edges_before, 0);
        assert_eq!(report.cache_lines_touched_by_hot_edges_after, 0);
        let payload = report.field("payload").expect("payload placed");
        assert_eq!(payload.size_bytes, 80);
        assert_eq!(
            report.buckets[payload.bucket_id].kind,
            BucketKind::OversizedSpan
        );
    }

    #[test]
    fn test_transitive_4way_cluster_and_layout_sketch() {
        let fields = vec![
            mk_field("seq", 8, 8, true, 500),
            mk_field("f1", 16, 8, false, 800),
            mk_field("f2", 16, 8, false, 800),
            mk_field("f3", 16, 8, false, 800),
            mk_field("f4", 16, 8, false, 800),
            mk_field("g1", 24, 8, false, 400),
            mk_field("g2", 24, 8, false, 400),
        ];
        let edges = vec![
            mk_edge("f1", "f2", 1_000),
            mk_edge("f2", "f3", 950),
            mk_edge("f3", "f4", 900),
            mk_edge("g1", "g2", 800),
        ];

        let report = pack_struct_by_cache_affinity("PipelineCtx", &fields, &edges);

        let f1 = report.field("f1").expect("f1");
        let f2 = report.field("f2").expect("f2");
        let f3 = report.field("f3").expect("f3");
        let f4 = report.field("f4").expect("f4");
        assert_eq!(f1.start_cache_line, f2.start_cache_line);
        assert_eq!(f2.start_cache_line, f3.start_cache_line);
        assert_eq!(f3.start_cache_line, f4.start_cache_line);

        let g1 = report.field("g1").expect("g1");
        let g2 = report.field("g2").expect("g2");
        assert_eq!(g1.start_cache_line, g2.start_cache_line);
        assert_ne!(g1.start_cache_line, f1.start_cache_line);

        assert_eq!(report.cache_lines_touched_by_hot_edges_after, 4);
        assert_eq!(report.cross_line_edge_weight_after, 0);
        assert_eq!(report.false_sharing_hazards_after, 0);

        let sketch = report.render_rust_layout_sketch();
        assert!(sketch.contains("#[repr(C)]"));
        assert!(sketch.contains("#[repr(align(128))]"));
        assert!(!sketch.contains("#[repr(align(64))]"));
        assert!(sketch.contains("pub struct PipelineCtx"));
        assert!(sketch.contains("CachePadded<[u8; 8]>"));
    }

    #[test]
    fn test_single_writer_sketch_forbids_blind_align64_unless_explicitly_opted_in() {
        let fields = vec![
            mk_field("hot_a", 32, 8, false, 1_000),
            mk_field("hot_b", 32, 8, false, 1_000),
            mk_field("cold_a", 32, 8, false, 10),
        ];
        let edges = vec![mk_edge("hot_a", "hot_b", 5_000)];

        let report = pack_struct_by_cache_affinity("SingleWriterState", &fields, &edges);
        assert!(report.cache_padded_fields.is_empty());
        assert!(report.struct_align_bytes >= CACHE_LINE_BYTES);

        let default_sketch = report.render_rust_layout_sketch();
        assert!(default_sketch.contains("#[repr(C)]"));
        assert!(!default_sketch.contains("#[repr(align(64))]"));
        assert!(!default_sketch.contains("#[repr(align(128))]"));

        let opt_in_sketch = report.render_rust_layout_sketch_with_opt_in(true);
        assert!(opt_in_sketch.contains("#[repr(align(64))]"));
    }
}
