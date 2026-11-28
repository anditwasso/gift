// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-LIFT-01, SPEC-RULEBOOK-01)
#![forbid(unsafe_code)]

//! Content-addressed `HoleId`, `gift-lift.lock.json` lockfile schema, 3-way semantic
//! merge for upstream synchronization, and deterministic 500-hole triage ranking (C-20).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero floating-point types or operations
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections exclusively
//!
//!   Stable `H-<32-hex>` SHA-256 content-addressed hole identifiers invariant to line insertions
//!   and comment/whitespace shifts

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Canonical schema version string for `gift-lift.lock.json`.
pub const LIFT_LOCK_SCHEMA: &str = "gift-lift-lock-v1";

/// Diagnostic code emitted when both upstream and human edits modify the same symbol.
pub const ERR_SYNC_CONFLICT: &str = "E-SYNC-CONFLICT";

const CONTENT_HASH_DOMAIN: &[u8] = b"gift-content-hash-v1\0";
const HOLE_ID_DOMAIN: &[u8] = b"gift-hole-id-v1\0";

const TIER0_BASE_SCORE: u64 = 3_000_000_000;
const TIER1_BASE_SCORE: u64 = 2_000_000_000;
const TIER2_BASE_SCORE: u64 = 1_000_000_000;
const FAN_IN_CAP: u32 = 100_000;
const HEAT_CAP: u32 = 100_000;
const FAN_IN_WEIGHT: u64 = 1_000;
const HEAT_WEIGHT: u64 = 100;

/// Deterministic SHA-256 digest over a byte slice.
pub fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Computes a deterministic 64-hex-character domain-separated SHA-256 content hash string.
pub fn content_hash_hex(content: &str) -> String {
    let normalized = normalize_ast_subtree(content);
    let mut hasher = Sha256::new();
    hasher.update(CONTENT_HASH_DOMAIN);
    hasher.update(normalized.as_bytes());
    let digest = hasher.finalize();
    encode_hex_lower(&digest)
}

/// Normalizes an AST subtree string so line insertions, indentation shifts,
/// and `//` line comments do not alter content-addressed hashes or `HoleId`s.
pub fn normalize_ast_subtree(raw: &str) -> String {
    let mut stripped = String::with_capacity(raw.len());
    for line in raw.lines() {
        let code_part = match line.split_once("//") {
            Some((before, _)) => before,
            None => line,
        };
        let trimmed = code_part.trim();
        if !trimmed.is_empty() {
            if !stripped.is_empty() {
                stripped.push(' ');
            }
            let mut prev_ws = false;
            for ch in trimmed.chars() {
                if ch.is_whitespace() {
                    if !prev_ws {
                        stripped.push(' ');
                        prev_ws = true;
                    }
                } else {
                    stripped.push(ch);
                    prev_ws = false;
                }
            }
        }
    }
    stripped
}

/// Content-addressed identifier for a lifted `decide` hole (`H-<32-hex>`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HoleId(pub String);

impl HoleId {
    /// Computes a deterministic content-addressed `HoleId` (`H-<32-hex>`) using
    /// domain-separated SHA-256 (128-bit prefix) over
    /// `(rel_path, symbol_name, normalized_subtree, ordinal)`.
    pub fn compute(
        rel_path: &str,
        symbol_name: &str,
        normalized_subtree: &str,
        ordinal: usize,
    ) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(HOLE_ID_DOMAIN);
        hasher.update((rel_path.len() as u64).to_le_bytes());
        hasher.update(rel_path.as_bytes());
        hasher.update((symbol_name.len() as u64).to_le_bytes());
        hasher.update(symbol_name.as_bytes());
        hasher.update((normalized_subtree.len() as u64).to_le_bytes());
        hasher.update(normalized_subtree.as_bytes());
        hasher.update((ordinal as u64).to_le_bytes());
        let digest = hasher.finalize();
        Self(format!("H-{}", encode_hex_lower(&digest[..16])))
    }

    /// Normalizes a raw source subtree and computes its content-addressed `HoleId`.
    pub fn from_raw_subtree(
        rel_path: &str,
        symbol_name: &str,
        raw_subtree: &str,
        ordinal: usize,
    ) -> Self {
        let normalized = normalize_ast_subtree(raw_subtree);
        Self::compute(rel_path, symbol_name, &normalized, ordinal)
    }

    /// Returns the underlying `H-<32-hex>` string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Locked per-symbol state recorded in `gift-lift.lock.json`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LiftLockSymbol {
    pub rel_path: String,
    pub symbol: String,
    pub upstream_ast_hash: String,
    pub base_gift_hash: String,
    pub resolved_holes: Vec<String>,
}

/// Deterministic `gift-lift.lock.json` lockfile tracking lifted symbols across upstream commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftLiftLockfile {
    pub schema: String,
    pub upstream_commit: String,
    pub symbols: BTreeMap<String, LiftLockSymbol>,
}

impl GiftLiftLockfile {
    /// Creates an empty lockfile tagged with [`LIFT_LOCK_SCHEMA`].
    pub fn new(upstream_commit: impl Into<String>) -> Self {
        Self {
            schema: String::from(LIFT_LOCK_SCHEMA),
            upstream_commit: upstream_commit.into(),
            symbols: BTreeMap::new(),
        }
    }

    /// Canonical deterministic map key for a `(rel_path, symbol)` pair.
    pub fn canonical_key(rel_path: &str, symbol: &str) -> String {
        format!("{rel_path}::{symbol}")
    }

    /// Inserts or updates a symbol entry with canonically sorted, deduplicated `resolved_holes`.
    pub fn upsert_symbol(&mut self, mut entry: LiftLockSymbol) {
        let unique: BTreeSet<String> = entry.resolved_holes.into_iter().collect();
        entry.resolved_holes = unique.into_iter().collect();
        let key = Self::canonical_key(&entry.rel_path, &entry.symbol);
        self.symbols.insert(key, entry);
    }

    /// Serializes the lockfile to deterministic pretty JSON (`BTreeMap` key order).
    pub fn to_canonical_json(&self) -> Result<String, String> {
        if self.schema.is_empty() {
            return Err(String::from("E-LIFT-LOCK-SCHEMA: schema must not be empty"));
        }
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("E-LIFT-LOCK-JSON: failed to serialize lockfile: {err}"))
    }

    /// Deserializes and validates a `gift-lift.lock.json` payload.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        let parsed: Self = serde_json::from_str(raw)
            .map_err(|err| format!("E-LIFT-LOCK-JSON: invalid lockfile JSON: {err}"))?;
        if parsed.schema != LIFT_LOCK_SCHEMA {
            return Err(format!(
                "E-LIFT-LOCK-SCHEMA: unsupported schema `{}` (expected `{LIFT_LOCK_SCHEMA}`)",
                parsed.schema
            ));
        }
        Ok(parsed)
    }
}

/// Outcome of a 3-way semantic merge for a single lifted symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeAction {
    KeepHuman,
    FastForwardUpstream,
    ConflictPendingReview {
        symbol: String,
        conflict_code: String,
    },
    ArchiveDeleted,
}

/// Performs a 3-way semantic merge for one lifted symbol against its lockfile base:
///
///   Upstream deleted (`upstream_new_ast_hash == None`) -> `MergeAction::ArchiveDeleted`
///
///   Upstream unchanged (`new == base.upstream_ast_hash`) -> `MergeAction::KeepHuman`
///   (preserving all human-resolved holes and local `.gift` refinements)
///
///   Upstream changed and human untouched -> `MergeAction::FastForwardUpstream`
///
///   Upstream changed AND human edited (hash or resolved holes differ from base) ->
///   `MergeAction::ConflictPendingReview { symbol, conflict_code: ERR_SYNC_CONFLICT }`
///   downgrading only this conflicting symbol.
pub fn three_way_merge_symbol(
    base: &LiftLockSymbol,
    current_human_gift_hash: &str,
    current_resolved_holes: &[String],
    upstream_new_ast_hash: Option<&str>,
) -> MergeAction {
    let Some(new_upstream_hash) = upstream_new_ast_hash else {
        return MergeAction::ArchiveDeleted;
    };

    if new_upstream_hash == base.upstream_ast_hash {
        return MergeAction::KeepHuman;
    }

    let base_holes: BTreeSet<&str> = base.resolved_holes.iter().map(String::as_str).collect();
    let curr_holes: BTreeSet<&str> = current_resolved_holes.iter().map(String::as_str).collect();
    let human_edited = current_human_gift_hash != base.base_gift_hash || curr_holes != base_holes;

    if human_edited {
        MergeAction::ConflictPendingReview {
            symbol: base.symbol.clone(),
            conflict_code: String::from(ERR_SYNC_CONFLICT),
        }
    } else {
        MergeAction::FastForwardUpstream
    }
}

/// Snapshot of a human-maintained `.gift` symbol on disk during upstream sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanSymbolSnapshot {
    pub current_gift_hash: String,
    pub resolved_holes: Vec<String>,
}

/// Snapshot of a symbol parsed from the new upstream revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpstreamSymbolSnapshot {
    pub rel_path: String,
    pub symbol: String,
    pub upstream_ast_hash: String,
    pub lifted_gift_hash: String,
}

/// Deterministic summary produced by synchronizing a lockfile against a new upstream commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncUpstreamReport {
    pub from_commit: String,
    pub to_commit: String,
    pub actions: BTreeMap<String, MergeAction>,
    pub downgraded_symbols: Vec<String>,
    pub added_upstream_symbols: Vec<String>,
    pub kept_human_count: usize,
    pub fast_forwarded_count: usize,
    pub conflict_count: usize,
    pub archived_deleted_count: usize,
    pub updated_lockfile: GiftLiftLockfile,
}

/// Executes 3-way semantic merge across all symbols in `base_lock`, preserving
/// human-resolved holes on unchanged symbols, fast-forwarding untouched symbols,
/// archiving deleted symbols, and downgrading only conflicting symbols with `E-SYNC-CONFLICT`.
pub fn sync_upstream_lockfile(
    base_lock: &GiftLiftLockfile,
    new_upstream_commit: &str,
    human_state: &BTreeMap<String, HumanSymbolSnapshot>,
    upstream_state: &BTreeMap<String, UpstreamSymbolSnapshot>,
) -> SyncUpstreamReport {
    let mut actions: BTreeMap<String, MergeAction> = BTreeMap::new();
    let mut downgraded_symbols: Vec<String> = Vec::new();
    let mut added_upstream_symbols: Vec<String> = Vec::new();
    let mut kept_human_count = 0usize;
    let mut fast_forwarded_count = 0usize;
    let mut conflict_count = 0usize;
    let mut archived_deleted_count = 0usize;

    let mut updated_lockfile = GiftLiftLockfile::new(new_upstream_commit);

    for (key, base_sym) in &base_lock.symbols {
        let human = human_state.get(key);
        let current_gift_hash = human
            .map(|h| h.current_gift_hash.as_str())
            .unwrap_or(base_sym.base_gift_hash.as_str());
        let current_holes: &[String] = human
            .map(|h| h.resolved_holes.as_slice())
            .unwrap_or(base_sym.resolved_holes.as_slice());
        let upstream_opt = upstream_state.get(key);
        let upstream_hash_opt = upstream_opt.map(|u| u.upstream_ast_hash.as_str());

        let action = three_way_merge_symbol(
            base_sym,
            current_gift_hash,
            current_holes,
            upstream_hash_opt,
        );

        match &action {
            MergeAction::KeepHuman => {
                kept_human_count += 1;
                updated_lockfile.upsert_symbol(LiftLockSymbol {
                    rel_path: base_sym.rel_path.clone(),
                    symbol: base_sym.symbol.clone(),
                    upstream_ast_hash: base_sym.upstream_ast_hash.clone(),
                    base_gift_hash: current_gift_hash.to_owned(),
                    resolved_holes: current_holes.to_vec(),
                });
            }
            MergeAction::FastForwardUpstream => {
                fast_forwarded_count += 1;
                if let Some(up) = upstream_opt {
                    updated_lockfile.upsert_symbol(LiftLockSymbol {
                        rel_path: up.rel_path.clone(),
                        symbol: up.symbol.clone(),
                        upstream_ast_hash: up.upstream_ast_hash.clone(),
                        base_gift_hash: up.lifted_gift_hash.clone(),
                        resolved_holes: base_sym.resolved_holes.clone(),
                    });
                }
            }
            MergeAction::ConflictPendingReview { symbol, .. } => {
                conflict_count += 1;
                downgraded_symbols.push(symbol.clone());
                // Retain the base lock entry until the human resolves the conflict.
                updated_lockfile.upsert_symbol(base_sym.clone());
            }
            MergeAction::ArchiveDeleted => {
                archived_deleted_count += 1;
            }
        }
        actions.insert(key.clone(), action);
    }

    for (key, up) in upstream_state {
        if !base_lock.symbols.contains_key(key) {
            added_upstream_symbols.push(key.clone());
            updated_lockfile.upsert_symbol(LiftLockSymbol {
                rel_path: up.rel_path.clone(),
                symbol: up.symbol.clone(),
                upstream_ast_hash: up.upstream_ast_hash.clone(),
                base_gift_hash: up.lifted_gift_hash.clone(),
                resolved_holes: Vec::new(),
            });
        }
    }

    SyncUpstreamReport {
        from_commit: base_lock.upstream_commit.clone(),
        to_commit: new_upstream_commit.to_owned(),
        actions,
        downgraded_symbols,
        added_upstream_symbols,
        kept_human_count,
        fast_forwarded_count,
        conflict_count,
        archived_deleted_count,
        updated_lockfile,
    }
}

/// Risk tier classifying lifted `decide` holes for 500-hole triage prioritization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HoleRiskTier {
    Tier0Critical,
    Tier1ControlFlow,
    Tier2Diagnostic,
}

impl HoleRiskTier {
    /// Returns the deterministic base priority score for this risk tier.
    pub fn base_score(self) -> u64 {
        match self {
            Self::Tier0Critical => TIER0_BASE_SCORE,
            Self::Tier1ControlFlow => TIER1_BASE_SCORE,
            Self::Tier2Diagnostic => TIER2_BASE_SCORE,
        }
    }

    /// Returns a concise human-readable tier label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tier0Critical => "Tier0Critical",
            Self::Tier1ControlFlow => "Tier1ControlFlow",
            Self::Tier2Diagnostic => "Tier2Diagnostic",
        }
    }
}

/// Unranked input record describing a lifted `decide` hole for triage scoring.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoleTriageInput {
    pub hole_id: HoleId,
    pub rel_path: String,
    pub symbol: String,
    pub risk_tier: HoleRiskTier,
    pub call_graph_fan_in: u32,
    pub dynamic_coverage_heat: u32,
    pub summary: String,
}

/// Deterministically ranked triage item with 1-based rank and integer priority score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedHole {
    pub rank: usize,
    pub priority_score: u64,
    pub hole_id: HoleId,
    pub rel_path: String,
    pub symbol: String,
    pub risk_tier: HoleRiskTier,
    pub call_graph_fan_in: u32,
    pub dynamic_coverage_heat: u32,
    pub summary: String,
}

/// Computes the deterministic integer priority score for a single hole using
/// risk tier, call-graph fan-in, and dynamic coverage heat (zero floating-point).
pub fn score_hole_for_triage(
    risk_tier: HoleRiskTier,
    call_graph_fan_in: u32,
    dynamic_coverage_heat: u32,
) -> u64 {
    let tier_part = risk_tier.base_score();
    let fan_in_part = u64::from(call_graph_fan_in.min(FAN_IN_CAP)).saturating_mul(FAN_IN_WEIGHT);
    let heat_part = u64::from(dynamic_coverage_heat.min(HEAT_CAP)).saturating_mul(HEAT_WEIGHT);
    tier_part
        .saturating_add(fan_in_part)
        .saturating_add(heat_part)
}

/// Deterministically ranks lifted holes for triage by risk tier, call-graph fan-in,
/// and dynamic coverage heat, with canonical tie-breaking on `(rel_path, symbol, hole_id)`.
pub fn rank_holes_for_triage(holes: &[HoleTriageInput]) -> Vec<RankedHole> {
    let mut ranked: Vec<RankedHole> = holes
        .iter()
        .map(|item| RankedHole {
            rank: 0,
            priority_score: score_hole_for_triage(
                item.risk_tier,
                item.call_graph_fan_in,
                item.dynamic_coverage_heat,
            ),
            hole_id: item.hole_id.clone(),
            rel_path: item.rel_path.clone(),
            symbol: item.symbol.clone(),
            risk_tier: item.risk_tier,
            call_graph_fan_in: item.call_graph_fan_in,
            dynamic_coverage_heat: item.dynamic_coverage_heat,
            summary: item.summary.clone(),
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.priority_score
            .cmp(&a.priority_score)
            .then_with(|| a.risk_tier.cmp(&b.risk_tier))
            .then_with(|| b.call_graph_fan_in.cmp(&a.call_graph_fan_in))
            .then_with(|| b.dynamic_coverage_heat.cmp(&a.dynamic_coverage_heat))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
            .then_with(|| a.symbol.cmp(&b.symbol))
            .then_with(|| a.hole_id.cmp(&b.hole_id))
    });

    for (idx, item) in ranked.iter_mut().enumerate() {
        item.rank = idx + 1;
    }

    ranked
}

/// Renders a Markdown triage table for CLI reporting.
pub fn render_triage_markdown(ranked: &[RankedHole], limit: Option<usize>) -> String {
    let shown = match limit {
        Some(n) => &ranked[..ranked.len().min(n)],
        None => ranked,
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Lifted Hole Triage ({} shown / {} total)\n",
        shown.len(),
        ranked.len()
    );
    let _ = writeln!(
        out,
        "| Rank | HoleId | Tier | Score | Fan-In | Heat | Location | Summary |"
    );
    let _ = writeln!(
        out,
        "| ---: | :--- | :--- | ---: | ---: | ---: | :--- | :--- |"
    );
    for row in shown {
        let _ = writeln!(
            out,
            "| {} | `{}` | {} | {} | {} | {} | `{}::{}` | {} |",
            row.rank,
            row.hole_id.as_str(),
            row.risk_tier.label(),
            row.priority_score,
            row.call_graph_fan_in,
            row.dynamic_coverage_heat,
            row.rel_path,
            row.symbol,
            row.summary.replace('|', "\\|")
        );
    }
    out
}

/// Renders a Markdown report for an upstream 3-way semantic sync run.
pub fn render_sync_markdown(report: &SyncUpstreamReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Upstream Semantic Sync (`{}` -> `{}`)\n",
        report.from_commit, report.to_commit
    );
    let _ = writeln!(
        out,
        "- Kept human: {}\n- Fast-forwarded upstream: {}\n- Conflicts (`{ERR_SYNC_CONFLICT}`): {}\n- Archived deleted: {}\n- Added upstream: {}\n",
        report.kept_human_count,
        report.fast_forwarded_count,
        report.conflict_count,
        report.archived_deleted_count,
        report.added_upstream_symbols.len()
    );
    let _ = writeln!(out, "| Symbol Key | Action |");
    let _ = writeln!(out, "| :--- | :--- |");
    for (key, action) in &report.actions {
        let label = match action {
            MergeAction::KeepHuman => String::from("KeepHuman"),
            MergeAction::FastForwardUpstream => String::from("FastForwardUpstream"),
            MergeAction::ConflictPendingReview {
                symbol,
                conflict_code,
            } => format!("ConflictPendingReview(`{symbol}`, `{conflict_code}`)"),
            MergeAction::ArchiveDeleted => String::from("ArchiveDeleted"),
        };
        let _ = writeln!(out, "| `{key}` | {label} |");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hole_id_stable_across_line_insertions_and_comments() {
        let original = "if amount > limit {\n    decide(\"overflow_policy\")\n}";
        let shifted_with_comments = "\n\n// Inserted header comment\n// Another shifted line\n    if   amount > limit {\n        // inline comment\n        decide(\"overflow_policy\")\n    }\n";

        let id_original = HoleId::from_raw_subtree("src/ledger.rs", "transfer", original, 0);
        let id_shifted =
            HoleId::from_raw_subtree("src/ledger.rs", "transfer", shifted_with_comments, 0);

        assert_eq!(id_original, id_shifted);
        assert!(id_original.as_str().starts_with("H-"));
        assert_eq!(id_original.as_str().len(), 34);
        assert!(
            id_original.as_str()[2..]
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn hole_id_distinguishes_path_symbol_subtree_and_ordinal() {
        let norm = normalize_ast_subtree("decide(\"retry_backoff\")");
        let base = HoleId::compute("src/net.rs", "send_rpc", &norm, 0);
        let diff_ordinal = HoleId::compute("src/net.rs", "send_rpc", &norm, 1);
        let diff_symbol = HoleId::compute("src/net.rs", "recv_rpc", &norm, 0);
        let diff_path = HoleId::compute("src/rpc.rs", "send_rpc", &norm, 0);
        let diff_subtree = HoleId::compute("src/net.rs", "send_rpc", "decide(\"retry_jitter\")", 0);

        let all: BTreeSet<HoleId> = [base, diff_ordinal, diff_symbol, diff_path, diff_subtree]
            .into_iter()
            .collect();
        assert_eq!(all.len(), 5);
    }

    #[test]
    fn three_way_merge_preserves_human_holes_when_upstream_unchanged() {
        let base = LiftLockSymbol {
            rel_path: String::from("src/consensus.rs"),
            symbol: String::from("on_vote"),
            upstream_ast_hash: String::from("aaaa000011112222"),
            base_gift_hash: String::from("bbbb000011112222"),
            resolved_holes: vec![String::from("H-0000000000000001")],
        };

        let action = three_way_merge_symbol(
            &base,
            "cccc999988887777",
            &[
                String::from("H-0000000000000001"),
                String::from("H-0000000000000002"),
            ],
            Some("aaaa000011112222"),
        );

        assert_eq!(action, MergeAction::KeepHuman);
    }

    #[test]
    fn three_way_merge_fast_forwards_untouched_symbol() {
        let base = LiftLockSymbol {
            rel_path: String::from("src/codec.rs"),
            symbol: String::from("decode_frame"),
            upstream_ast_hash: String::from("1111222233334444"),
            base_gift_hash: String::from("5555666677778888"),
            resolved_holes: vec![String::from("H-000000000000000a")],
        };

        let action = three_way_merge_symbol(
            &base,
            "5555666677778888",
            &[String::from("H-000000000000000a")],
            Some("9999aaaabbbbcccc"),
        );

        assert_eq!(action, MergeAction::FastForwardUpstream);
    }

    #[test]
    fn three_way_merge_emits_conflict_and_downgrades_only_conflicting_symbol() {
        let mut lock = GiftLiftLockfile::new("commit-base-001");
        lock.upsert_symbol(LiftLockSymbol {
            rel_path: String::from("src/raft.rs"),
            symbol: String::from("append_entries"),
            upstream_ast_hash: String::from("up_a_v1"),
            base_gift_hash: String::from("gift_a_v1"),
            resolved_holes: vec![String::from("H-0000000000000010")],
        });
        lock.upsert_symbol(LiftLockSymbol {
            rel_path: String::from("src/raft.rs"),
            symbol: String::from("heartbeat"),
            upstream_ast_hash: String::from("up_b_v1"),
            base_gift_hash: String::from("gift_b_v1"),
            resolved_holes: Vec::new(),
        });
        lock.upsert_symbol(LiftLockSymbol {
            rel_path: String::from("src/raft.rs"),
            symbol: String::from("request_vote"),
            upstream_ast_hash: String::from("up_c_v1"),
            base_gift_hash: String::from("gift_c_v1"),
            resolved_holes: vec![String::from("H-0000000000000020")],
        });

        let mut human = BTreeMap::new();
        human.insert(
            GiftLiftLockfile::canonical_key("src/raft.rs", "append_entries"),
            HumanSymbolSnapshot {
                current_gift_hash: String::from("gift_a_human_v2"),
                resolved_holes: vec![
                    String::from("H-0000000000000010"),
                    String::from("H-0000000000000011"),
                ],
            },
        );
        human.insert(
            GiftLiftLockfile::canonical_key("src/raft.rs", "request_vote"),
            HumanSymbolSnapshot {
                current_gift_hash: String::from("gift_c_human_v2"),
                resolved_holes: vec![
                    String::from("H-0000000000000020"),
                    String::from("H-0000000000000021"),
                ],
            },
        );

        let mut upstream = BTreeMap::new();
        upstream.insert(
            GiftLiftLockfile::canonical_key("src/raft.rs", "append_entries"),
            UpstreamSymbolSnapshot {
                rel_path: String::from("src/raft.rs"),
                symbol: String::from("append_entries"),
                upstream_ast_hash: String::from("up_a_v2"),
                lifted_gift_hash: String::from("gift_a_up_v2"),
            },
        );
        upstream.insert(
            GiftLiftLockfile::canonical_key("src/raft.rs", "heartbeat"),
            UpstreamSymbolSnapshot {
                rel_path: String::from("src/raft.rs"),
                symbol: String::from("heartbeat"),
                upstream_ast_hash: String::from("up_b_v2"),
                lifted_gift_hash: String::from("gift_b_up_v2"),
            },
        );
        upstream.insert(
            GiftLiftLockfile::canonical_key("src/raft.rs", "request_vote"),
            UpstreamSymbolSnapshot {
                rel_path: String::from("src/raft.rs"),
                symbol: String::from("request_vote"),
                upstream_ast_hash: String::from("up_c_v1"),
                lifted_gift_hash: String::from("gift_c_v1"),
            },
        );

        let report = sync_upstream_lockfile(&lock, "commit-head-002", &human, &upstream);

        assert_eq!(report.conflict_count, 1);
        assert_eq!(report.fast_forwarded_count, 1);
        assert_eq!(report.kept_human_count, 1);
        assert_eq!(report.archived_deleted_count, 0);
        assert_eq!(
            report.downgraded_symbols,
            vec![String::from("append_entries")]
        );
        assert_eq!(
            report.actions.get("src/raft.rs::append_entries"),
            Some(&MergeAction::ConflictPendingReview {
                symbol: String::from("append_entries"),
                conflict_code: String::from(ERR_SYNC_CONFLICT),
            })
        );
        assert_eq!(
            report.actions.get("src/raft.rs::heartbeat"),
            Some(&MergeAction::FastForwardUpstream)
        );
        assert_eq!(
            report.actions.get("src/raft.rs::request_vote"),
            Some(&MergeAction::KeepHuman)
        );
    }

    #[test]
    fn three_way_merge_archives_deleted_upstream_symbol() {
        let base = LiftLockSymbol {
            rel_path: String::from("src/legacy.rs"),
            symbol: String::from("old_hook"),
            upstream_ast_hash: String::from("deadbeef00000001"),
            base_gift_hash: String::from("deadbeef00000002"),
            resolved_holes: Vec::new(),
        };

        let action = three_way_merge_symbol(&base, "deadbeef00000002", &[], None);
        assert_eq!(action, MergeAction::ArchiveDeleted);
    }

    #[test]
    fn triage_ranking_prioritizes_tier_fan_in_and_dynamic_heat() {
        let inputs = vec![
            HoleTriageInput {
                hole_id: HoleId::compute("src/diag.rs", "log_err", "decide(\"fmt\")", 0),
                rel_path: String::from("src/diag.rs"),
                symbol: String::from("log_err"),
                risk_tier: HoleRiskTier::Tier2Diagnostic,
                call_graph_fan_in: 500,
                dynamic_coverage_heat: 900,
                summary: String::from("Diagnostic formatting hole"),
            },
            HoleTriageInput {
                hole_id: HoleId::compute("src/ctrl.rs", "route", "decide(\"branch\")", 0),
                rel_path: String::from("src/ctrl.rs"),
                symbol: String::from("route"),
                risk_tier: HoleRiskTier::Tier1ControlFlow,
                call_graph_fan_in: 12,
                dynamic_coverage_heat: 40,
                summary: String::from("Control flow dispatch"),
            },
            HoleTriageInput {
                hole_id: HoleId::compute("src/auth.rs", "verify_sig", "decide(\"sig\")", 0),
                rel_path: String::from("src/auth.rs"),
                symbol: String::from("verify_sig"),
                risk_tier: HoleRiskTier::Tier0Critical,
                call_graph_fan_in: 8,
                dynamic_coverage_heat: 100,
                summary: String::from("Signature verification critical invariant"),
            },
            HoleTriageInput {
                hole_id: HoleId::compute("src/auth.rs", "check_acl", "decide(\"acl\")", 0),
                rel_path: String::from("src/auth.rs"),
                symbol: String::from("check_acl"),
                risk_tier: HoleRiskTier::Tier0Critical,
                call_graph_fan_in: 25,
                dynamic_coverage_heat: 10,
                summary: String::from("High fan-in critical ACL guard"),
            },
        ];

        let ranked = rank_holes_for_triage(&inputs);
        assert_eq!(ranked.len(), 4);
        assert_eq!(ranked[0].rank, 1);
        assert_eq!(ranked[0].symbol, "check_acl");
        assert_eq!(ranked[1].rank, 2);
        assert_eq!(ranked[1].symbol, "verify_sig");
        assert_eq!(ranked[2].rank, 3);
        assert_eq!(ranked[2].symbol, "route");
        assert_eq!(ranked[3].rank, 4);
        assert_eq!(ranked[3].symbol, "log_err");
        assert!(ranked[0].priority_score > ranked[1].priority_score);
        assert!(ranked[1].priority_score > ranked[2].priority_score);
        assert!(ranked[2].priority_score > ranked[3].priority_score);
    }

    #[test]
    fn triage_scales_deterministically_to_500_holes_and_lockfile_roundtrips() {
        let mut forward: Vec<HoleTriageInput> = Vec::with_capacity(500);
        for i in 0..500usize {
            let tier = match i % 3 {
                0 => HoleRiskTier::Tier0Critical,
                1 => HoleRiskTier::Tier1ControlFlow,
                _ => HoleRiskTier::Tier2Diagnostic,
            };
            let rel_path = format!("src/mod_{:02}.rs", i % 25);
            let symbol = format!("fn_{i:03}");
            let subtree = format!("decide(\"hole_{i}\")");
            forward.push(HoleTriageInput {
                hole_id: HoleId::compute(&rel_path, &symbol, &subtree, i % 4),
                rel_path,
                symbol,
                risk_tier: tier,
                call_graph_fan_in: ((i * 7) % 120) as u32,
                dynamic_coverage_heat: ((i * 13) % 500) as u32,
                summary: format!("Synthetic hole #{i}"),
            });
        }
        let mut reversed = forward.clone();
        reversed.reverse();

        let r1 = rank_holes_for_triage(&forward);
        let r2 = rank_holes_for_triage(&reversed);
        assert_eq!(r1.len(), 500);
        assert_eq!(r1, r2);
        assert_eq!(r1[0].risk_tier, HoleRiskTier::Tier0Critical);
        assert_eq!(r1[499].risk_tier, HoleRiskTier::Tier2Diagnostic);

        let mut lock = GiftLiftLockfile::new("abc123def456");
        lock.upsert_symbol(LiftLockSymbol {
            rel_path: String::from("src/mod_00.rs"),
            symbol: String::from("fn_000"),
            upstream_ast_hash: content_hash_hex("fn fn_000() { 1 }"),
            base_gift_hash: content_hash_hex("fn fn_000() -> Int { 1 }"),
            resolved_holes: vec![r1[0].hole_id.0.clone(), r1[0].hole_id.0.clone()],
        });
        let json = lock.to_canonical_json().expect("serialize lockfile");
        let parsed = GiftLiftLockfile::from_json(&json).expect("deserialize lockfile");
        assert_eq!(lock, parsed);
        assert_eq!(
            parsed
                .symbols
                .get("src/mod_00.rs::fn_000")
                .expect("symbol present")
                .resolved_holes
                .len(),
            1
        );
    }

    #[test]
    fn content_hash_hex_uses_cryptographic_sha256() {
        let h1 = content_hash_hex("fn f() { // comment\n  1\n}");
        let h2 = content_hash_hex("fn f() { 1 }");
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
        assert!(
            h1.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert_eq!(
            encode_hex_lower(&sha256_bytes(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
