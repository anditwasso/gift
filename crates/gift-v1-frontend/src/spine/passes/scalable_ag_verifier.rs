// SPDX-License-Identifier: MPL-2.0
// @spec(SCALE-MODULAR-AG-VERIFIER)
#![forbid(unsafe_code)]

//! Wave Horizon Track 2 — O(|F|) Scalable Modular Assume-Guarantee Verification
//! Scheduler (`p1_scalable_ag_verifier`).
//!
//! Schedules incremental formal verification across arbitrarily large Gift
//! monorepos in time proportional ONLY to the edited function set `F` (and, for
//! contract/signature edits, the 1-hop direct callers of `F`), never to total
//! monorepo size `|V|`:
//!
//!
//!   **Content-Addressed `GFC1` Function Summaries** ([`FnContractSummary`]):
//!    Separates each function's identity into orthogonal cryptographic digests:
//!
//!   `signature_hash`: canonicalized parameter, return, and effect signature;
//!
//!   `contract_hash`: canonicalized Assume-Guarantee specification
//!      (`requires` / `ensures` / `invariant`);
//!
//!   `body_hash`: canonicalized implementation body;
//!
//!   `gfc1_cert_digest`: content-addressed `GFC1` certificate digest binding
//!      the summary and its direct callee set.
//!
//!   **Incremental Reverse-Dependency & Certificate Store** ([`ModularAgStore`]):
//!    Maintains verified [`FnContractSummary`] records, content-addressed
//!    [`Gfc1SummaryCert`] entries, and exact 1-hop reverse-dependency edges
//!    (`callee -> direct callers`) using strictly deterministic `BTreeMap` and
//!    `BTreeSet` collections.
//!
//!   **Early-Cutoff Proof Stability & 1-Hop AG Boundary**
//!    ([`compute_minimal_reverify_set`]):
//!
//!   **Body-only edit**: when only `body_hash` (or private internal callees)
//!      changes while `(signature_hash, contract_hash)` stays identical, the
//!      scheduler re-verifies ONLY that single function (`reverify_set.len() == 1`)
//!      and skips 100% of its callers without even traversing reverse edges.
//!
//!   **Contract or signature edit**: when `contract_hash` or `signature_hash`
//!      changes, the scheduler invalidates ONLY direct 1-hop callers under
//!      Assume-Guarantee modularity, never triggering transitive whole-repo
//!      cascades while those callers' own contracts remain satisfied.
//!
//!   **Exact Integer Telemetry**: reports cache hits, work units touched, and
//!      cache hit rate in exact integer basis points (`10_000 bps = 100.00%`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// ============================================================================
// Constants
// ============================================================================

/// Wire-contract magic prefix for content-addressed `GFC1` verification summaries.
pub const GFC1_SUMMARY_MAGIC: &str = "GFC1";

/// Schema version embedded in every `GFC1` Assume-Guarantee certificate digest.
pub const GFC1_SCHEMA_VERSION: u32 = 1;

/// Exact integer basis-point scale (`10_000` bps equals 100.00%).
pub const BPS_SCALE: u32 = 10_000;

const DOMAIN_SIGNATURE: &[u8] = b"GIFT-AG-SIG-V1\0";
const DOMAIN_CONTRACT: &[u8] = b"GIFT-AG-CONTRACT-V1\0";
const DOMAIN_BODY: &[u8] = b"GIFT-AG-BODY-V1\0";
const DOMAIN_GFC1_CERT: &[u8] = b"GFC1-AG-CERT-V1\0";

// ============================================================================
// Deterministic Cryptographic Hashing Helpers
// ============================================================================

/// Computes a domain-separated SHA-256 digest (`sha256:<64-lowercase-hex>`).
///
/// Length-prefixes `payload` to eliminate concatenation ambiguity across
/// variable-length inputs.
pub fn hash_domain_tagged(domain: &[u8], payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update((payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    let digest = hasher.finalize();
    format!(
        "sha256:{}",
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

/// Computes the canonical `signature_hash` for a normalized function signature.
pub fn hash_signature(canonical_signature: &str) -> String {
    hash_domain_tagged(DOMAIN_SIGNATURE, canonical_signature.as_bytes())
}

/// Computes the canonical `contract_hash` for a normalized Assume-Guarantee contract.
pub fn hash_contract(canonical_contract: &str) -> String {
    hash_domain_tagged(DOMAIN_CONTRACT, canonical_contract.as_bytes())
}

/// Computes the canonical `body_hash` for a normalized function body.
pub fn hash_body(canonical_body: &str) -> String {
    hash_domain_tagged(DOMAIN_BODY, canonical_body.as_bytes())
}

/// Computes the deterministic content-addressed `GFC1` certificate digest
/// (`gfc1:sha256:<64-lowercase-hex>`) for a function contract summary.
pub fn compute_gfc1_cert_digest(
    fn_id: &str,
    signature_hash: &str,
    contract_hash: &str,
    body_hash: &str,
    callees: &BTreeSet<String>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_GFC1_CERT);
    hasher.update(GFC1_SUMMARY_MAGIC.as_bytes());
    hasher.update(GFC1_SCHEMA_VERSION.to_le_bytes());

    for field in [fn_id, signature_hash, contract_hash, body_hash] {
        hasher.update((field.len() as u64).to_le_bytes());
        hasher.update(field.as_bytes());
    }

    hasher.update((callees.len() as u64).to_le_bytes());
    for callee in callees {
        hasher.update((callee.len() as u64).to_le_bytes());
        hasher.update(callee.as_bytes());
    }

    let digest = hasher.finalize();
    format!(
        "gfc1:sha256:{}",
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}

/// Computes an exact integer cache hit rate in basis points (`0..=10_000`).
///
/// Returns `BPS_SCALE` (`10_000`) when `total_functions == 0` (vacuously 100%
/// cache-clean) and saturates at `BPS_SCALE` if `cache_hits >= total_functions`.
pub fn compute_hit_rate_bps(cache_hits: usize, total_functions: usize) -> u32 {
    if total_functions == 0 || cache_hits >= total_functions {
        return BPS_SCALE;
    }
    let scaled = (cache_hits as u128) * u128::from(BPS_SCALE);
    (scaled / (total_functions as u128)) as u32
}

// ============================================================================
// Core Public Types
// ============================================================================

/// Content-addressed Assume-Guarantee summary for a single function.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FnContractSummary {
    /// Canonical fully-qualified function identifier (e.g. `ledger::transfer`).
    pub fn_id: String,
    /// Content hash of the canonicalized function signature (parameters, return type, effects).
    pub signature_hash: String,
    /// Content hash of the canonicalized Assume-Guarantee contract (`requires` / `ensures`).
    pub contract_hash: String,
    /// Content hash of the canonicalized function body implementation.
    pub body_hash: String,
    /// Content-addressed `GFC1` summary certificate digest for this function version.
    pub gfc1_cert_digest: String,
    /// Deterministic sorted set of direct callees referenced by this function.
    pub callees: BTreeSet<String>,
}

impl FnContractSummary {
    /// Constructs a [`FnContractSummary`] from pre-computed component hashes and
    /// derives its canonical `GFC1` certificate digest.
    pub fn new(
        fn_id: impl Into<String>,
        signature_hash: impl Into<String>,
        contract_hash: impl Into<String>,
        body_hash: impl Into<String>,
        callees: BTreeSet<String>,
    ) -> Self {
        let fn_id = fn_id.into();
        let signature_hash = signature_hash.into();
        let contract_hash = contract_hash.into();
        let body_hash = body_hash.into();
        let gfc1_cert_digest = compute_gfc1_cert_digest(
            &fn_id,
            &signature_hash,
            &contract_hash,
            &body_hash,
            &callees,
        );
        Self {
            fn_id,
            signature_hash,
            contract_hash,
            body_hash,
            gfc1_cert_digest,
            callees,
        }
    }

    /// Constructs a [`FnContractSummary`] by hashing canonicalized signature,
    /// contract, and body source strings.
    pub fn from_sources(
        fn_id: impl Into<String>,
        canonical_signature: &str,
        canonical_contract: &str,
        canonical_body: &str,
        callees: BTreeSet<String>,
    ) -> Self {
        Self::new(
            fn_id,
            hash_signature(canonical_signature),
            hash_contract(canonical_contract),
            hash_body(canonical_body),
            callees,
        )
    }

    /// Returns `true` when both `signature_hash` and `contract_hash` match `other`,
    /// preserving the Assume-Guarantee interface visible to all callers.
    pub fn interface_equals(&self, other: &Self) -> bool {
        self.signature_hash == other.signature_hash && self.contract_hash == other.contract_hash
    }

    /// Returns `true` when `(signature_hash, contract_hash)` stayed identical
    /// while `body_hash` (or private internal callees) changed.
    pub fn is_body_only_edit(&self, updated: &Self) -> bool {
        self.interface_equals(updated)
            && (self.body_hash != updated.body_hash || self.callees != updated.callees)
    }

    /// Returns `true` when signature, contract, body, and callees are all identical.
    pub fn is_unchanged(&self, updated: &Self) -> bool {
        self.interface_equals(updated)
            && self.body_hash == updated.body_hash
            && self.callees == updated.callees
    }

    /// Verifies that `gfc1_cert_digest` matches the canonical digest of the
    /// summary's fields.
    pub fn has_valid_cert_digest(&self) -> bool {
        self.gfc1_cert_digest
            == compute_gfc1_cert_digest(
                &self.fn_id,
                &self.signature_hash,
                &self.contract_hash,
                &self.body_hash,
                &self.callees,
            )
    }
}

/// Content-addressed `GFC1` summary certificate persisted in [`ModularAgStore`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Gfc1SummaryCert {
    /// Content-addressed `GFC1` digest key (`gfc1:sha256:...`).
    pub cert_digest: String,
    /// Function identifier covered by this certificate.
    pub fn_id: String,
    /// Verified `signature_hash`.
    pub signature_hash: String,
    /// Verified `contract_hash`.
    pub contract_hash: String,
    /// Verified `body_hash`.
    pub body_hash: String,
    /// Store revision at which this certificate was first recorded.
    pub verified_revision: u64,
}

/// Classification of an edited function relative to its stored summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum EditClassification {
    /// Signature, contract, body, and callees are identical: zero re-verification.
    Unchanged,
    /// Function was not previously present in the store.
    Added,
    /// Only `body_hash` (or private internal callees) changed while
    /// `(signature_hash, contract_hash)` stayed identical (early-cutoff stability).
    BodyOnlyEarlyCutoff,
    /// `contract_hash` changed while `signature_hash` stayed identical (1-hop invalidation).
    ContractChanged,
    /// `signature_hash` changed, with or without a `contract_hash` change (1-hop invalidation).
    SignatureChanged,
}

/// Justification for why a function appears in [`ReverifyPlan::reverify_set`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReverifyReason {
    /// Brand-new function requiring initial Assume-Guarantee proof checking.
    NewFunction,
    /// Private body edit with identical `(signature_hash, contract_hash)`;
    /// callers are skipped via early-cutoff proof stability.
    EditedBodyEarlyCutoff,
    /// Function's own contract or signature was edited.
    EditedContractOrSignature,
    /// Direct 1-hop caller of one or more callees whose contract or signature changed.
    DirectCallerOfChangedCallee {
        /// Direct callees whose `contract_hash` or `signature_hash` changed.
        changed_callees: BTreeSet<String>,
    },
}

/// Minimal deterministic re-verification schedule produced by
/// [`compute_minimal_reverify_set`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReverifyPlan {
    /// Minimal sorted set of function IDs that must be re-verified.
    pub reverify_set: BTreeSet<String>,
    /// Per-function justification for every entry in `reverify_set`.
    pub reasons: BTreeMap<String, ReverifyReason>,
    /// Classification for every function present in `updated_fns`.
    pub edit_classifications: BTreeMap<String, EditClassification>,
    /// Number of edited functions that achieved early-cutoff proof stability.
    pub early_cutoff_count: usize,
    /// Number of direct 1-hop callers invalidated due to callee contract/signature edits.
    pub direct_callers_invalidated: usize,
    /// Number of functions in the monorepo universe whose cached `GFC1` certs are reused.
    pub cache_hits: usize,
    /// Total number of functions across the store and `updated_fns`.
    pub total_functions: usize,
    /// Exact integer cache hit rate in basis points (`0..=10_000`, where `10_000` = 100.00%).
    pub cache_hit_rate_bps: u32,
    /// Exact count of edited nodes and 1-hop reverse edges inspected during planning.
    pub work_units_touched: usize,
}

impl ReverifyPlan {
    /// Returns `true` when zero functions require re-verification.
    pub fn is_empty(&self) -> bool {
        self.reverify_set.is_empty()
    }

    /// Returns `true` when every scheduled re-verification is an early-cutoff
    /// body-only edit with zero caller invalidations.
    pub fn is_early_cutoff_only(&self) -> bool {
        !self.reverify_set.is_empty()
            && self.direct_callers_invalidated == 0
            && self.early_cutoff_count == self.reverify_set.len()
    }

    /// Formats a compact, deterministic single-line human-readable telemetry summary.
    pub fn summary_line(&self) -> String {
        let mut out = String::new();
        let whole_pct = self.cache_hit_rate_bps / 100;
        let frac_pct = self.cache_hit_rate_bps % 100;
        let _ = write!(
            out,
            "reverify={}/{} cache_hits={} ({}.{:02}%) early_cutoff={} direct_callers={} work_units={}",
            self.reverify_set.len(),
            self.total_functions,
            self.cache_hits,
            whole_pct,
            frac_pct,
            self.early_cutoff_count,
            self.direct_callers_invalidated,
            self.work_units_touched,
        );
        out
    }
}

/// Summary of state changes produced by [`ModularAgStore::apply_reverify_outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ApplyOutcome {
    /// Number of function summaries committed into the store.
    pub summaries_committed: usize,
    /// Number of brand-new content-addressed `GFC1` certificates inserted.
    pub new_certs_stored: usize,
    /// Number of summaries that matched an already-stored `GFC1` certificate digest.
    pub existing_certs_reused: usize,
    /// Store revision after committing the batch.
    pub resulting_revision: u64,
}

// ============================================================================
// Modular Assume-Guarantee Store
// ============================================================================

/// Persistent incremental store of content-addressed `GFC1` function summaries
/// and 1-hop reverse-dependency edges (`callee -> direct callers`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModularAgStore {
    summaries: BTreeMap<String, FnContractSummary>,
    certs_by_digest: BTreeMap<String, Gfc1SummaryCert>,
    reverse_deps: BTreeMap<String, BTreeSet<String>>,
    revision: u64,
}

impl ModularAgStore {
    /// Creates an empty [`ModularAgStore`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of active functions tracked in the store.
    pub fn len(&self) -> usize {
        self.summaries.len()
    }

    /// Returns `true` when the store tracks zero functions.
    pub fn is_empty(&self) -> bool {
        self.summaries.is_empty()
    }

    /// Returns the monotonically increasing revision counter.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the stored [`FnContractSummary`] for `fn_id`, if present.
    pub fn get_summary(&self, fn_id: &str) -> Option<&FnContractSummary> {
        self.summaries.get(fn_id)
    }

    /// Returns a content-addressed [`Gfc1SummaryCert`] by its `gfc1_cert_digest`.
    pub fn get_cert(&self, cert_digest: &str) -> Option<&Gfc1SummaryCert> {
        self.certs_by_digest.get(cert_digest)
    }

    /// Returns `true` if a `GFC1` certificate with `cert_digest` is cached.
    pub fn has_cert(&self, cert_digest: &str) -> bool {
        self.certs_by_digest.contains_key(cert_digest)
    }

    /// Returns the total number of distinct content-addressed `GFC1` certificates stored.
    pub fn cert_count(&self) -> usize {
        self.certs_by_digest.len()
    }

    /// Returns the set of direct 1-hop callers of `fn_id`, if any exist.
    pub fn direct_callers(&self, fn_id: &str) -> Option<&BTreeSet<String>> {
        self.reverse_deps.get(fn_id)
    }

    /// Returns the number of direct 1-hop callers of `fn_id`.
    pub fn direct_caller_count(&self, fn_id: &str) -> usize {
        self.reverse_deps.get(fn_id).map_or(0, BTreeSet::len)
    }

    /// Inserts or updates a verified [`FnContractSummary`], incrementally updating
    /// only the changed reverse-dependency edges in `O(|old_callees| + |new_callees|)`
    /// time and recording its content-addressed `GFC1` certificate.
    ///
    /// Returns `true` if a new `GFC1` certificate was inserted, or `false` if the
    /// exact certificate digest was already present in the content-addressed store.
    pub fn upsert_verified(&mut self, summary: FnContractSummary) -> bool {
        let fn_id = summary.fn_id.clone();

        if let Some(prev) = self.summaries.get(&fn_id) {
            for old_callee in &prev.callees {
                if !summary.callees.contains(old_callee) {
                    let should_prune = if let Some(callers) = self.reverse_deps.get_mut(old_callee)
                    {
                        callers.remove(&fn_id);
                        callers.is_empty()
                    } else {
                        false
                    };
                    if should_prune {
                        self.reverse_deps.remove(old_callee);
                    }
                }
            }
            for new_callee in &summary.callees {
                if !prev.callees.contains(new_callee) {
                    self.reverse_deps
                        .entry(new_callee.clone())
                        .or_default()
                        .insert(fn_id.clone());
                }
            }
        } else {
            for new_callee in &summary.callees {
                self.reverse_deps
                    .entry(new_callee.clone())
                    .or_default()
                    .insert(fn_id.clone());
            }
        }

        self.revision = self.revision.saturating_add(1);

        let is_new_cert = !self.certs_by_digest.contains_key(&summary.gfc1_cert_digest);
        if is_new_cert {
            self.certs_by_digest.insert(
                summary.gfc1_cert_digest.clone(),
                Gfc1SummaryCert {
                    cert_digest: summary.gfc1_cert_digest.clone(),
                    fn_id: summary.fn_id.clone(),
                    signature_hash: summary.signature_hash.clone(),
                    contract_hash: summary.contract_hash.clone(),
                    body_hash: summary.body_hash.clone(),
                    verified_revision: self.revision,
                },
            );
        }

        self.summaries.insert(fn_id, summary);
        is_new_cert
    }

    /// Inserts or updates a batch of verified summaries.
    pub fn upsert_batch_verified(
        &mut self,
        summaries: impl IntoIterator<Item = FnContractSummary>,
    ) -> ApplyOutcome {
        let mut outcome = ApplyOutcome::default();
        for summary in summaries {
            outcome.summaries_committed += 1;
            if self.upsert_verified(summary) {
                outcome.new_certs_stored += 1;
            } else {
                outcome.existing_certs_reused += 1;
            }
        }
        outcome.resulting_revision = self.revision;
        outcome
    }

    /// Removes `fn_id` from the active summary table and cleans up its outgoing
    /// reverse-dependency edges. Historical content-addressed `GFC1` certificates
    /// remain cached for future revert/branch cache hits.
    pub fn remove_fn(&mut self, fn_id: &str) -> Option<FnContractSummary> {
        let removed = self.summaries.remove(fn_id)?;
        for old_callee in &removed.callees {
            let should_prune = if let Some(callers) = self.reverse_deps.get_mut(old_callee) {
                callers.remove(fn_id);
                callers.is_empty()
            } else {
                false
            };
            if should_prune {
                self.reverse_deps.remove(old_callee);
            }
        }
        self.revision = self.revision.saturating_add(1);
        Some(removed)
    }

    /// Commits newly verified summaries after executing a [`ReverifyPlan`].
    pub fn apply_reverify_outcome(
        &mut self,
        verified_summaries: &[FnContractSummary],
    ) -> ApplyOutcome {
        self.upsert_batch_verified(verified_summaries.iter().cloned())
    }
}

// ============================================================================
// O(|F|) Modular Assume-Guarantee Scheduler
// ============================================================================

/// Computes the minimal deterministic re-verification plan for `updated_fns`
/// against `store`.
///
/// # Complexity
///
///   **Body-only edits** (`signature_hash` and `contract_hash` unchanged):
///   `O(|F| log |V|)` — does NOT inspect reverse-dependency edges at all,
///   skipping 100% of callers regardless of fan-in.
///
///   **Contract or signature edits**:
///   `O(|F| log |V| + sum_{f in F_iface} deg_in(f) log |V|)` — inspects ONLY
///   1-hop direct callers of functions whose contract or signature changed,
///   never traversing transitive callers or the full monorepo graph.
pub fn compute_minimal_reverify_set(
    store: &ModularAgStore,
    updated_fns: &[FnContractSummary],
) -> ReverifyPlan {
    // Deduplicate updated_fns deterministically (last update wins per fn_id).
    let mut updated_map: BTreeMap<&str, &FnContractSummary> = BTreeMap::new();
    for summary in updated_fns {
        updated_map.insert(summary.fn_id.as_str(), summary);
    }

    let mut reverify_set: BTreeSet<String> = BTreeSet::new();
    let mut reasons: BTreeMap<String, ReverifyReason> = BTreeMap::new();
    let mut edit_classifications: BTreeMap<String, EditClassification> = BTreeMap::new();
    let mut direct_caller_triggers: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    let mut newly_added_count: usize = 0;
    let mut early_cutoff_count: usize = 0;
    let mut work_units_touched: usize = 0;

    for (&fn_id, &updated) in &updated_map {
        work_units_touched += 1;

        match store.get_summary(fn_id) {
            None => {
                newly_added_count += 1;
                edit_classifications.insert(fn_id.to_string(), EditClassification::Added);
                reverify_set.insert(fn_id.to_string());
                reasons.insert(fn_id.to_string(), ReverifyReason::NewFunction);

                // If any pre-existing function already carried a forward-reference
                // edge to this newly added symbol, schedule that 1-hop direct caller.
                if let Some(callers) = store.direct_callers(fn_id) {
                    for caller_id in callers {
                        work_units_touched += 1;
                        if caller_id != fn_id {
                            direct_caller_triggers
                                .entry(caller_id.clone())
                                .or_default()
                                .insert(fn_id.to_string());
                        }
                    }
                }
            }
            Some(prev) => {
                if prev.is_unchanged(updated) {
                    edit_classifications.insert(fn_id.to_string(), EditClassification::Unchanged);
                } else if prev.interface_equals(updated) {
                    // Early-cutoff proof stability: `(signature_hash, contract_hash)`
                    // stayed identical. Re-verify ONLY this single function and skip
                    // 100% of callers without reading `reverse_deps`.
                    early_cutoff_count += 1;
                    edit_classifications
                        .insert(fn_id.to_string(), EditClassification::BodyOnlyEarlyCutoff);
                    reverify_set.insert(fn_id.to_string());
                    reasons.insert(fn_id.to_string(), ReverifyReason::EditedBodyEarlyCutoff);
                } else {
                    // Interface changed: invalidate ONLY 1-hop direct callers under
                    // Assume-Guarantee modularity (never transitive whole-repo cascades).
                    let classification = if prev.signature_hash != updated.signature_hash {
                        EditClassification::SignatureChanged
                    } else {
                        EditClassification::ContractChanged
                    };
                    edit_classifications.insert(fn_id.to_string(), classification);
                    reverify_set.insert(fn_id.to_string());
                    reasons.insert(fn_id.to_string(), ReverifyReason::EditedContractOrSignature);

                    if let Some(callers) = store.direct_callers(fn_id) {
                        for caller_id in callers {
                            work_units_touched += 1;
                            if caller_id != fn_id {
                                direct_caller_triggers
                                    .entry(caller_id.clone())
                                    .or_default()
                                    .insert(fn_id.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let mut direct_callers_invalidated: usize = 0;
    for (caller_id, changed_callees) in direct_caller_triggers {
        if !reverify_set.contains(&caller_id) {
            direct_callers_invalidated += 1;
            reverify_set.insert(caller_id.clone());
            reasons.insert(
                caller_id,
                ReverifyReason::DirectCallerOfChangedCallee { changed_callees },
            );
        }
    }

    let total_functions = store.len() + newly_added_count;
    let cache_hits = total_functions.saturating_sub(reverify_set.len());
    let cache_hit_rate_bps = compute_hit_rate_bps(cache_hits, total_functions);

    ReverifyPlan {
        reverify_set,
        reasons,
        edit_classifications,
        early_cutoff_count,
        direct_callers_invalidated,
        cache_hits,
        total_functions,
        cache_hit_rate_bps,
        work_units_touched,
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn callees(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    fn make_fn(
        id: &str,
        sig: &str,
        contract: &str,
        body: &str,
        deps: &[&str],
    ) -> FnContractSummary {
        FnContractSummary::from_sources(id, sig, contract, body, callees(deps))
    }

    #[test]
    fn test_private_body_edit_skips_1000_callers() {
        let mut store = ModularAgStore::new();
        let leaf = make_fn(
            "core::compute_fee",
            "fn(amount: u64) -> u64",
            "requires amount <= 1_000_000; ensures result <= amount",
            "amount / 100",
            &[],
        );
        store.upsert_verified(leaf);

        for i in 0..1_000usize {
            let caller_id = format!("svc::handler_{i:04}");
            let caller = make_fn(
                &caller_id,
                "fn(x: u64) -> u64",
                "requires x <= 1_000_000; ensures result <= x",
                &format!("core::compute_fee(x) + 0 /* {i} */"),
                &["core::compute_fee"],
            );
            store.upsert_verified(caller);
        }

        assert_eq!(store.len(), 1_001);
        assert_eq!(store.direct_caller_count("core::compute_fee"), 1_000);

        // Edit ONLY the private body of `core::compute_fee`; signature and contract stay identical.
        let edited_leaf = make_fn(
            "core::compute_fee",
            "fn(amount: u64) -> u64",
            "requires amount <= 1_000_000; ensures result <= amount",
            "(amount * 10) / 1000",
            &[],
        );

        let plan = compute_minimal_reverify_set(&store, &[edited_leaf]);

        assert_eq!(plan.reverify_set.len(), 1);
        assert!(plan.reverify_set.contains("core::compute_fee"));
        assert_eq!(
            plan.reasons.get("core::compute_fee"),
            Some(&ReverifyReason::EditedBodyEarlyCutoff)
        );
        assert_eq!(
            plan.edit_classifications.get("core::compute_fee"),
            Some(&EditClassification::BodyOnlyEarlyCutoff)
        );
        assert_eq!(plan.early_cutoff_count, 1);
        assert_eq!(plan.direct_callers_invalidated, 0);
        assert_eq!(plan.total_functions, 1_001);
        assert_eq!(plan.cache_hits, 1_000);
        assert_eq!(plan.cache_hit_rate_bps, 9_990);
        assert_eq!(plan.work_units_touched, 1);
        assert!(plan.is_early_cutoff_only());
        assert!(plan.summary_line().contains("99.90%"));
    }

    #[test]
    fn test_contract_edit_invalidates_only_direct_callers_no_transitive_cascade() {
        let mut store = ModularAgStore::new();

        // Tier 0: leaf
        store.upsert_verified(make_fn(
            "ledger::debit",
            "fn(bal: u64, amt: u64) -> u64",
            "requires bal >= amt; ensures result == bal - amt",
            "bal - amt",
            &[],
        ));

        // Tier 1: 2 direct callers of leaf
        store.upsert_verified(make_fn(
            "ledger::transfer",
            "fn(a: u64, b: u64, amt: u64) -> u64",
            "requires a >= amt; ensures result == a - amt",
            "ledger::debit(a, amt)",
            &["ledger::debit"],
        ));
        store.upsert_verified(make_fn(
            "ledger::withdraw",
            "fn(a: u64, amt: u64) -> u64",
            "requires a >= amt; ensures result == a - amt",
            "ledger::debit(a, amt)",
            &["ledger::debit"],
        ));

        // Tier 2: 50 callers of Tier 1 (transitive 2-hop callers of leaf)
        for i in 0..50usize {
            let parent = if i % 2 == 0 {
                "ledger::transfer"
            } else {
                "ledger::withdraw"
            };
            store.upsert_verified(make_fn(
                &format!("api::endpoint_{i:02}"),
                "fn(x: u64) -> u64",
                "ensures result <= x",
                "call_tier1(x)",
                &[parent],
            ));
        }

        // Tier 3: 50 callers of Tier 2 (transitive 3-hop callers of leaf)
        for i in 0..50usize {
            let gp = format!("api::endpoint_{i:02}");
            store.upsert_verified(make_fn(
                &format!("gateway::route_{i:02}"),
                "fn(x: u64) -> u64",
                "ensures result <= x",
                "call_tier2(x)",
                &[gp.as_str()],
            ));
        }

        assert_eq!(store.len(), 103);

        // Change `contract_hash` of `ledger::debit` (signature unchanged).
        let updated_leaf = make_fn(
            "ledger::debit",
            "fn(bal: u64, amt: u64) -> u64",
            "requires bal >= amt && amt > 0; ensures result == bal - amt",
            "bal - amt",
            &[],
        );

        let plan = compute_minimal_reverify_set(&store, &[updated_leaf]);

        let expected: BTreeSet<String> =
            callees(&["ledger::debit", "ledger::transfer", "ledger::withdraw"]);
        assert_eq!(plan.reverify_set, expected);
        assert_eq!(
            plan.edit_classifications.get("ledger::debit"),
            Some(&EditClassification::ContractChanged)
        );
        assert_eq!(
            plan.reasons.get("ledger::debit"),
            Some(&ReverifyReason::EditedContractOrSignature)
        );
        assert_eq!(
            plan.reasons.get("ledger::transfer"),
            Some(&ReverifyReason::DirectCallerOfChangedCallee {
                changed_callees: callees(&["ledger::debit"]),
            })
        );
        assert_eq!(
            plan.reasons.get("ledger::withdraw"),
            Some(&ReverifyReason::DirectCallerOfChangedCallee {
                changed_callees: callees(&["ledger::debit"]),
            })
        );
        assert_eq!(plan.early_cutoff_count, 0);
        assert_eq!(plan.direct_callers_invalidated, 2);
        assert_eq!(plan.total_functions, 103);
        assert_eq!(plan.cache_hits, 100);
        assert_eq!(plan.cache_hit_rate_bps, 9_708);
        // Touched 1 edited fn + 2 direct caller edges = 3 work units (never touched 100 transitive nodes).
        assert_eq!(plan.work_units_touched, 3);
        assert!(!plan.is_early_cutoff_only());
    }

    #[test]
    fn test_signature_edit_invalidates_only_direct_callers() {
        let mut store = ModularAgStore::new();
        store.upsert_verified(make_fn(
            "auth::verify_token",
            "fn(tok: u64) -> bool",
            "ensures result == true || result == false",
            "tok != 0",
            &[],
        ));
        for i in 0..3usize {
            store.upsert_verified(make_fn(
                &format!("auth::guard_{i}"),
                "fn(tok: u64) -> bool",
                "ensures true",
                "auth::verify_token(tok)",
                &["auth::verify_token"],
            ));
        }
        for i in 0..20usize {
            store.upsert_verified(make_fn(
                &format!("http::handler_{i:02}"),
                "fn(tok: u64) -> bool",
                "ensures true",
                "auth::guard_0(tok)",
                &["auth::guard_0"],
            ));
        }

        let updated = make_fn(
            "auth::verify_token",
            "fn(tok: u64, epoch: u64) -> bool",
            "ensures result == true || result == false",
            "tok != 0 && epoch > 0",
            &[],
        );
        let plan = compute_minimal_reverify_set(&store, &[updated]);

        assert_eq!(plan.reverify_set.len(), 4);
        assert_eq!(
            plan.edit_classifications.get("auth::verify_token"),
            Some(&EditClassification::SignatureChanged)
        );
        assert_eq!(plan.direct_callers_invalidated, 3);
        assert_eq!(plan.cache_hits, 20);
        assert_eq!(plan.total_functions, 24);
    }

    #[test]
    fn test_unchanged_edit_achieves_100_percent_cache_hit() {
        let mut store = ModularAgStore::new();
        let f1 = make_fn("m::f1", "fn() -> u64", "ensures result == 1", "1", &[]);
        let f2 = make_fn(
            "m::f2",
            "fn() -> u64",
            "ensures result == 2",
            "m::f1() + 1",
            &["m::f1"],
        );
        store.upsert_verified(f1.clone());
        store.upsert_verified(f2.clone());

        let plan = compute_minimal_reverify_set(&store, &[f1, f2]);
        assert!(plan.is_empty());
        assert_eq!(plan.reverify_set.len(), 0);
        assert_eq!(plan.cache_hits, 2);
        assert_eq!(plan.total_functions, 2);
        assert_eq!(plan.cache_hit_rate_bps, BPS_SCALE);
        assert_eq!(
            plan.edit_classifications.get("m::f1"),
            Some(&EditClassification::Unchanged)
        );
        assert_eq!(
            plan.edit_classifications.get("m::f2"),
            Some(&EditClassification::Unchanged)
        );
    }

    #[test]
    fn test_cache_hit_rate_bps_exact_integer_boundaries() {
        assert_eq!(compute_hit_rate_bps(0, 0), BPS_SCALE);
        assert_eq!(compute_hit_rate_bps(0, 100), 0);
        assert_eq!(compute_hit_rate_bps(100, 100), BPS_SCALE);
        assert_eq!(compute_hit_rate_bps(150, 100), BPS_SCALE);
        assert_eq!(compute_hit_rate_bps(500, 1_000), 5_000);
        assert_eq!(compute_hit_rate_bps(999, 1_000), 9_990);
        assert_eq!(compute_hit_rate_bps(1, 3), 3_333);
        assert_eq!(compute_hit_rate_bps(2, 3), 6_666);
    }

    #[test]
    fn test_multi_function_mixed_batch_body_contract_unchanged_and_added() {
        let mut store = ModularAgStore::new();

        // Body-edited target with 20 callers (all 20 must be skipped).
        store.upsert_verified(make_fn(
            "a::fast_path",
            "fn(x: u64) -> u64",
            "ensures result == x",
            "x",
            &[],
        ));
        for i in 0..20usize {
            store.upsert_verified(make_fn(
                &format!("a::caller_{i:02}"),
                "fn(x: u64) -> u64",
                "ensures result == x",
                "a::fast_path(x)",
                &["a::fast_path"],
            ));
        }

        // Contract-edited target with 2 direct callers and 10 transitive callers.
        store.upsert_verified(make_fn(
            "b::policy",
            "fn(x: u64) -> bool",
            "ensures result == (x > 0)",
            "x > 0",
            &[],
        ));
        store.upsert_verified(make_fn(
            "b::direct_1",
            "fn(x: u64) -> bool",
            "ensures true",
            "b::policy(x)",
            &["b::policy"],
        ));
        store.upsert_verified(make_fn(
            "b::direct_2",
            "fn(x: u64) -> bool",
            "ensures true",
            "b::policy(x)",
            &["b::policy"],
        ));
        for i in 0..10usize {
            store.upsert_verified(make_fn(
                &format!("b::trans_{i:02}"),
                "fn(x: u64) -> bool",
                "ensures true",
                "b::direct_1(x)",
                &["b::direct_1"],
            ));
        }

        // Unchanged function.
        let unchanged = make_fn("c::stable", "fn() -> u64", "ensures result == 7", "7", &[]);
        store.upsert_verified(unchanged.clone());

        assert_eq!(store.len(), 35);

        let batch = vec![
            make_fn(
                "a::fast_path",
                "fn(x: u64) -> u64",
                "ensures result == x",
                "x + 0",
                &[],
            ),
            make_fn(
                "b::policy",
                "fn(x: u64) -> bool",
                "ensures result == (x > 10)",
                "x > 10",
                &[],
            ),
            unchanged,
            make_fn(
                "d::brand_new",
                "fn(v: u64) -> u64",
                "ensures result == v + 1",
                "v + 1",
                &[],
            ),
        ];

        let plan = compute_minimal_reverify_set(&store, &batch);

        let expected = callees(&[
            "a::fast_path",
            "b::policy",
            "b::direct_1",
            "b::direct_2",
            "d::brand_new",
        ]);
        assert_eq!(plan.reverify_set, expected);
        assert_eq!(plan.early_cutoff_count, 1);
        assert_eq!(plan.direct_callers_invalidated, 2);
        assert_eq!(plan.total_functions, 36);
        assert_eq!(plan.cache_hits, 31);
        assert_eq!(plan.cache_hit_rate_bps, compute_hit_rate_bps(31, 36));
        assert_eq!(
            plan.edit_classifications.get("d::brand_new"),
            Some(&EditClassification::Added)
        );
        assert_eq!(
            plan.reasons.get("d::brand_new"),
            Some(&ReverifyReason::NewFunction)
        );
    }

    #[test]
    fn test_diamond_call_graph_shared_direct_caller_deduplication() {
        let mut store = ModularAgStore::new();
        store.upsert_verified(make_fn(
            "d::bottom",
            "fn() -> u64",
            "ensures result == 1",
            "1",
            &[],
        ));
        store.upsert_verified(make_fn(
            "d::left",
            "fn() -> u64",
            "ensures result == 2",
            "d::bottom() + 1",
            &["d::bottom"],
        ));
        store.upsert_verified(make_fn(
            "d::right",
            "fn() -> u64",
            "ensures result == 3",
            "d::bottom() + 2",
            &["d::bottom"],
        ));
        store.upsert_verified(make_fn(
            "d::top",
            "fn() -> u64",
            "ensures result == 5",
            "d::left() + d::right()",
            &["d::left", "d::right"],
        ));

        let updated_left = make_fn(
            "d::left",
            "fn() -> u64",
            "ensures result == 4",
            "d::bottom() + 3",
            &["d::bottom"],
        );
        let updated_right = make_fn(
            "d::right",
            "fn() -> u64",
            "ensures result == 6",
            "d::bottom() + 5",
            &["d::bottom"],
        );

        let plan = compute_minimal_reverify_set(&store, &[updated_left, updated_right]);

        assert_eq!(
            plan.reverify_set,
            callees(&["d::left", "d::right", "d::top"])
        );
        assert_eq!(plan.direct_callers_invalidated, 1);
        assert_eq!(
            plan.reasons.get("d::top"),
            Some(&ReverifyReason::DirectCallerOfChangedCallee {
                changed_callees: callees(&["d::left", "d::right"]),
            })
        );
        assert_eq!(plan.cache_hits, 1);
        assert_eq!(plan.cache_hit_rate_bps, 2_500);
    }

    #[test]
    fn test_self_recursive_contract_edit_not_double_counted() {
        let mut store = ModularAgStore::new();
        store.upsert_verified(make_fn(
            "math::fact",
            "fn(n: u64) -> u64",
            "requires n <= 12; ensures result >= 1",
            "if n == 0 { 1 } else { n * math::fact(n - 1) }",
            &["math::fact"],
        ));
        store.upsert_verified(make_fn(
            "app::main",
            "fn() -> u64",
            "ensures result >= 1",
            "math::fact(5)",
            &["math::fact"],
        ));

        let updated_fact = make_fn(
            "math::fact",
            "fn(n: u64) -> u64",
            "requires n <= 20; ensures result >= 1",
            "if n == 0 { 1 } else { n * math::fact(n - 1) }",
            &["math::fact"],
        );

        let plan = compute_minimal_reverify_set(&store, &[updated_fact]);
        assert_eq!(plan.reverify_set, callees(&["math::fact", "app::main"]));
        assert_eq!(
            plan.reasons.get("math::fact"),
            Some(&ReverifyReason::EditedContractOrSignature)
        );
        assert_eq!(plan.direct_callers_invalidated, 1);
    }

    #[test]
    fn test_reverse_dependency_edge_maintenance_on_callee_update_and_remove() {
        let mut store = ModularAgStore::new();
        store.upsert_verified(make_fn(
            "u::callee_old",
            "fn() -> u64",
            "ensures true",
            "1",
            &[],
        ));
        store.upsert_verified(make_fn(
            "u::callee_new",
            "fn() -> u64",
            "ensures true",
            "2",
            &[],
        ));
        store.upsert_verified(make_fn(
            "u::caller",
            "fn() -> u64",
            "ensures true",
            "u::callee_old()",
            &["u::callee_old"],
        ));

        assert_eq!(store.direct_caller_count("u::callee_old"), 1);
        assert_eq!(store.direct_caller_count("u::callee_new"), 0);

        // Retarget `u::caller` from `u::callee_old` to `u::callee_new`.
        store.upsert_verified(make_fn(
            "u::caller",
            "fn() -> u64",
            "ensures true",
            "u::callee_new()",
            &["u::callee_new"],
        ));
        assert_eq!(store.direct_caller_count("u::callee_old"), 0);
        assert_eq!(store.direct_caller_count("u::callee_new"), 1);

        // Removing `u::caller` cleans up its reverse edge from `u::callee_new`.
        let removed = store.remove_fn("u::caller");
        assert!(removed.is_some());
        assert_eq!(store.direct_caller_count("u::callee_new"), 0);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn test_gfc1_content_addressed_cert_determinism_and_apply_outcome() {
        let s1 = make_fn(
            "net::send",
            "fn(n: u64) -> u64",
            "requires n <= 65536; ensures result == n",
            "n",
            &["net::b", "net::a"],
        );
        let s2 = make_fn(
            "net::send",
            "fn(n: u64) -> u64",
            "requires n <= 65536; ensures result == n",
            "n",
            &["net::a", "net::b"],
        );
        assert_eq!(s1.gfc1_cert_digest, s2.gfc1_cert_digest);
        assert!(s1.gfc1_cert_digest.starts_with("gfc1:sha256:"));
        assert!(s1.has_valid_cert_digest());

        let mut store = ModularAgStore::new();
        let out1 = store.apply_reverify_outcome(std::slice::from_ref(&s1));
        assert_eq!(out1.summaries_committed, 1);
        assert_eq!(out1.new_certs_stored, 1);
        assert_eq!(out1.existing_certs_reused, 0);
        assert!(store.has_cert(&s1.gfc1_cert_digest));

        // Re-committing an identical summary reuses the content-addressed GFC1 cert.
        let out2 = store.apply_reverify_outcome(&[s2]);
        assert_eq!(out2.summaries_committed, 1);
        assert_eq!(out2.new_certs_stored, 0);
        assert_eq!(out2.existing_certs_reused, 1);
        assert_eq!(store.cert_count(), 1);
        assert_eq!(store.revision(), 2);

        let cert = store.get_cert(&s1.gfc1_cert_digest).expect("cert stored");
        assert_eq!(cert.fn_id, "net::send");
        assert_eq!(cert.verified_revision, 1);
    }
}
