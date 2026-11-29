//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use super::SplitMix64;

// ============================================================================
// Identifier Pools (Guaranteed Keyword-Free & Rust-2024 Safe)
// ============================================================================

const LOWER_STEMS: [&str; 12] = [
    "alpha", "beta", "gamma", "delta", "ledger", "quota", "margin", "tally", "vault", "epoch",
    "nonce", "flux",
];

const UPPER_STEMS: [&str; 12] = [
    "Ledger", "Vault", "Escrow", "Order", "Clearing", "Custody", "Coupon", "Batch", "Pocket",
    "Relay", "Ticket", "Journal",
];

pub(super) const VARIANT_STEMS: [&str; 8] = [
    "Credit", "Debit", "Fee", "Rebate", "Settle", "Hold", "Sweep", "Mint",
];

pub(super) const EFFECT_STEMS: [&str; 6] = [
    "AuditIo", "NetRpc", "DiskLog", "ClockSys", "DbStore", "KeyHsm",
];

pub(super) const AT_ATTR_STEMS: [&str; 6] = ["derive", "inline", "test", "dst", "cap", "cold"];

pub(super) fn fresh_lower(
    rng: &mut SplitMix64,
    used: &mut BTreeSet<String>,
    prefix: &str,
) -> String {
    loop {
        let stem = *rng.choose(&LOWER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}_{stem}_{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

pub(super) fn fresh_upper(
    rng: &mut SplitMix64,
    used: &mut BTreeSet<String>,
    prefix: &str,
) -> String {
    loop {
        let stem = *rng.choose(&UPPER_STEMS);
        let tag = rng.next_u64() % 10_000;
        let candidate = format!("{prefix}{stem}{tag}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
    }
}

pub(super) fn eval_cmp(cmp_idx: usize, lhs: i128, rhs: i128) -> (&'static str, bool) {
    match cmp_idx % 6 {
        0 => ("==", lhs == rhs),
        1 => ("!=", lhs != rhs),
        2 => ("<", lhs < rhs),
        3 => ("<=", lhs <= rhs),
        4 => (">", lhs > rhs),
        _ => (">=", lhs >= rhs),
    }
}
