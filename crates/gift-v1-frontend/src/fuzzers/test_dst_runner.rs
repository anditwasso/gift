// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Standalone `gift test` and Deterministic Simulation Testing (`dst`) harness.
//!
//! Pure `std` Rust 2024 implementation with deterministic PRNG (`SplitMix64`),
//! seed-driven fault injection (`FaultSchedule`), source target discovery,
//! multi-seed conservation runner with exact single-seed replay, and JSON/human
//! suite reporting.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

/// Domain separation salt for deriving fault schedules from a seed without
/// colliding with the workload `SplitMix64` stream.
const FAULT_SCHEDULE_SALT: u64 = 0xD6E8_FEB8_6659_FD93;

/// Deterministic 64-bit SplitMix64 pseudo-random number generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new `SplitMix64` initialized with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the internal state value.
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }

    /// Advances the PRNG and returns the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic pseudo-random `i64` in the inclusive range `[low, high]`.
    ///
    /// If `low >= high`, returns `low`.
    pub fn next_range(&mut self, low: i64, high: i64) -> i64 {
        if low >= high {
            return low;
        }
        let span: u128 = (i128::from(high) - i128::from(low) + 1) as u128;
        let sample = u128::from(self.next_u64());
        let offset = if span == (1u128 << 64) {
            sample
        } else {
            sample % span
        };
        (i128::from(low) + (offset as i128)) as i64
    }

    /// Returns `true` with probability `bps / 10_000`.
    pub fn next_bool_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        (self.next_u64() % 10_000) < u64::from(bps)
    }

    /// Derives a deterministic child stream mixed with `domain_tag`.
    #[must_use]
    pub fn fork(&self, domain_tag: u64) -> Self {
        let mut mixer = Self::new(self.state ^ domain_tag);
        let derived = mixer.next_u64();
        Self::new(derived)
    }
}

/// Fault classes injected during deterministic simulation testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaultKind {
    MessageDrop,
    ClockSkewMs(i64),
    DuplicateDelivery,
    NodePauseMs(u64),
}

impl fmt::Display for FaultKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MessageDrop => write!(f, "MessageDrop"),
            Self::ClockSkewMs(ms) => write!(f, "ClockSkewMs({ms})"),
            Self::DuplicateDelivery => write!(f, "DuplicateDelivery"),
            Self::NodePauseMs(ms) => write!(f, "NodePauseMs({ms})"),
        }
    }
}

/// Deterministic, seed-driven fault injection schedule keyed by simulation step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultSchedule {
    seed: u64,
    fault_rate_bps: u16,
    scheduled_faults: BTreeMap<usize, FaultKind>,
}

impl FaultSchedule {
    /// Creates an empty fault schedule bound to `seed` and `fault_rate_bps`.
    #[must_use]
    pub fn new(seed: u64, fault_rate_bps: u16) -> Self {
        Self {
            seed,
            fault_rate_bps,
            scheduled_faults: BTreeMap::new(),
        }
    }

    /// Deterministically generates a fault schedule across `0..steps`.
    #[must_use]
    pub fn generate(seed: u64, steps: usize, fault_rate_bps: u16) -> Self {
        let mut prng = SplitMix64::new(seed ^ FAULT_SCHEDULE_SALT);
        let mut scheduled_faults = BTreeMap::new();
        for step in 0..steps {
            if let Some(fault) = Self::sample_fault(&mut prng, fault_rate_bps) {
                scheduled_faults.insert(step, fault);
            }
        }
        Self {
            seed,
            fault_rate_bps,
            scheduled_faults,
        }
    }

    /// Samples an optional fault from `prng` at `fault_rate_bps` (out of 10,000).
    pub fn sample_fault(prng: &mut SplitMix64, fault_rate_bps: u16) -> Option<FaultKind> {
        if !prng.next_bool_bps(fault_rate_bps) {
            return None;
        }
        let kind = match prng.next_u64() % 4 {
            0 => FaultKind::MessageDrop,
            1 => FaultKind::ClockSkewMs(prng.next_range(-5_000, 5_000)),
            2 => FaultKind::DuplicateDelivery,
            _ => FaultKind::NodePauseMs(prng.next_range(1, 2_000) as u64),
        };
        Some(kind)
    }

    /// Returns the seed used to build this schedule.
    #[must_use]
    pub const fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the configured fault rate in basis points (0..=10_000).
    #[must_use]
    pub const fn fault_rate_bps(&self) -> u16 {
        self.fault_rate_bps
    }

    /// Returns the fault scheduled at `step`, if any.
    #[must_use]
    pub fn fault_for_step(&self, step: usize) -> Option<FaultKind> {
        self.scheduled_faults.get(&step).copied()
    }

    /// Returns all scheduled faults in deterministic step order.
    #[must_use]
    pub fn faults(&self) -> &BTreeMap<usize, FaultKind> {
        &self.scheduled_faults
    }

    /// Returns the total number of scheduled faults.
    #[must_use]
    pub fn total_faults(&self) -> usize {
        self.scheduled_faults.len()
    }

    /// Explicitly inserts or overrides a fault at `step`.
    pub fn insert_fault(&mut self, step: usize, fault: FaultKind) {
        self.scheduled_faults.insert(step, fault);
    }
}

/// Configuration for a Deterministic Simulation Testing (`dst`) run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DstConfig {
    pub initial_seed: u64,
    pub num_seeds: usize,
    pub steps_per_seed: usize,
    pub fault_rate_bps: u16,
}

impl Default for DstConfig {
    fn default() -> Self {
        Self {
            initial_seed: 1,
            num_seeds: 64,
            steps_per_seed: 256,
            fault_rate_bps: 500,
        }
    }
}

impl DstConfig {
    /// Creates a single-seed replay configuration for reproducing a failing seed.
    #[must_use]
    pub const fn single_seed(seed: u64, steps_per_seed: usize, fault_rate_bps: u16) -> Self {
        Self {
            initial_seed: seed,
            num_seeds: 1,
            steps_per_seed,
            fault_rate_bps,
        }
    }
}

/// Outcome of running a single `gift test` / `dst` test case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCaseResult {
    pub name: String,
    pub passed: bool,
    pub seeds_run: usize,
    pub failing_seed: Option<u64>,
    pub failure_reason: Option<String>,
    pub repro_cmd: Option<String>,
}

/// Aggregated report for a suite of DST test cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DstSuiteReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub results: Vec<TestCaseResult>,
}

impl DstSuiteReport {
    /// Builds a `DstSuiteReport` by tallying `results`.
    #[must_use]
    pub fn from_results(results: Vec<TestCaseResult>) -> Self {
        let total = results.len();
        let passed = results.iter().filter(|r| r.passed).count();
        let failed = total - passed;
        Self {
            total,
            passed,
            failed,
            results,
        }
    }

    /// Returns `true` when zero test cases failed.
    #[must_use]
    pub const fn all_passed(&self) -> bool {
        self.failed == 0
    }

    /// Serializes the suite report into deterministic JSON.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\n");
        let _ = writeln!(out, "  \"total\": {},", self.total);
        let _ = writeln!(out, "  \"passed\": {},", self.passed);
        let _ = writeln!(out, "  \"failed\": {},", self.failed);
        out.push_str("  \"results\": [");
        if !self.results.is_empty() {
            out.push('\n');
        }
        for (idx, result) in self.results.iter().enumerate() {
            out.push_str("    {\n");
            let _ = writeln!(out, "      \"name\": \"{}\",", escape_json_str(&result.name));
            let _ = writeln!(out, "      \"passed\": {},", result.passed);
            let _ = writeln!(out, "      \"seeds_run\": {},", result.seeds_run);
            match result.failing_seed {
                Some(seed) => {
                    let _ = writeln!(out, "      \"failing_seed\": {seed},");
                }
                None => {
                    out.push_str("      \"failing_seed\": null,\n");
                }
            }
            match &result.failure_reason {
                Some(reason) => {
                    let _ = writeln!(
                        out,
                        "      \"failure_reason\": \"{}\",",
                        escape_json_str(reason)
                    );
                }
                None => {
                    out.push_str("      \"failure_reason\": null,\n");
                }
            }
            match &result.repro_cmd {
                Some(cmd) => {
                    let _ = writeln!(out, "      \"repro_cmd\": \"{}\"", escape_json_str(cmd));
                }
                None => {
                    out.push_str("      \"repro_cmd\": null\n");
                }
            }
            if idx + 1 < self.results.len() {
                out.push_str("    },\n");
            } else {
                out.push_str("    }\n");
            }
        }
        if self.results.is_empty() {
            out.push_str("]\n");
        } else {
            out.push_str("  ]\n");
        }
        out.push('}');
        out
    }

    /// Formats a human-readable summary of the DST suite results.
    #[must_use]
    pub fn to_human_summary(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "DST Suite Summary: {}/{} passed, {} failed",
            self.passed, self.total, self.failed
        );
        for result in &self.results {
            if result.passed {
                let _ = writeln!(
                    out,
                    "  [PASS] {} ({} seeds)",
                    result.name, result.seeds_run
                );
            } else {
                let seed_display = result
                    .failing_seed
                    .map_or_else(|| "none".to_string(), |s| s.to_string());
                let _ = writeln!(
                    out,
                    "  [FAIL] {} (seeds_run={}, failing_seed={})",
                    result.name, result.seeds_run, seed_display
                );
                if let Some(reason) = &result.failure_reason {
                    let _ = writeln!(out, "    reason: {reason}");
                }
                if let Some(cmd) = &result.repro_cmd {
                    let _ = writeln!(out, "    repro:  {cmd}");
                }
            }
        }
        out
    }
}

/// Discovers `fn test_*` and `design *` target names from Gift source code.
///
/// Strips `//` line comments, `/* ... */` block comments, and double-quoted
/// string literals before scanning, returning unique target names in source
/// discovery order.
#[must_use]
pub fn discover_test_and_design_targets(src: &str) -> Vec<String> {
    let cleaned = strip_comments_and_strings(src);
    let tokens = tokenize_words(&cleaned);
    let mut seen = BTreeSet::new();
    let mut targets = Vec::new();

    let mut i = 0;
    while i + 1 < tokens.len() {
        match tokens[i].as_str() {
            "fn" => {
                let candidate = &tokens[i + 1];
                if candidate.starts_with("test_")
                    && is_valid_ident(candidate)
                    && seen.insert(candidate.clone())
                {
                    targets.push(candidate.clone());
                }
                i += 2;
            }
            "design" => {
                let candidate = &tokens[i + 1];
                if is_valid_ident(candidate) && seen.insert(candidate.clone()) {
                    targets.push(candidate.clone());
                }
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    targets
}

/// Runs a deterministic conservation / invariant simulation across `cfg.num_seeds`.
///
/// Each seed `s = cfg.initial_seed.wrapping_add(seed_idx as u64)` initializes a
/// fresh `SplitMix64::new(s)` and a fresh `FaultSchedule::generate(s, cfg.steps_per_seed, cfg.fault_rate_bps)`.
/// Stops immediately on the first failing seed and emits the exact replay command
/// `giftc test --seed <seed> --filter <name>`. Re-running with
/// `DstConfig::single_seed(failing_seed, cfg.steps_per_seed, cfg.fault_rate_bps)`
/// reproduces the exact same failure deterministically.
pub fn run_conservation_dst<F>(name: &str, cfg: &DstConfig, step_fn: F) -> TestCaseResult
where
    F: Fn(&mut SplitMix64, usize, Option<FaultKind>) -> Result<(), String>,
{
    for seed_idx in 0..cfg.num_seeds {
        let seed = cfg.initial_seed.wrapping_add(seed_idx as u64);
        let mut prng = SplitMix64::new(seed);
        let schedule = FaultSchedule::generate(seed, cfg.steps_per_seed, cfg.fault_rate_bps);

        for step in 0..cfg.steps_per_seed {
            let fault = schedule.fault_for_step(step);
            if let Err(reason) = step_fn(&mut prng, step, fault) {
                return TestCaseResult {
                    name: name.to_string(),
                    passed: false,
                    seeds_run: seed_idx + 1,
                    failing_seed: Some(seed),
                    failure_reason: Some(reason),
                    repro_cmd: Some(format!("giftc test --seed {seed} --filter {name}")),
                };
            }
        }
    }

    TestCaseResult {
        name: name.to_string(),
        passed: true,
        seeds_run: cfg.num_seeds,
        failing_seed: None,
        failure_reason: None,
        repro_cmd: None,
    }
}

fn escape_json_str(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\x08' => escaped.push_str("\\b"),
            '\x0c' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(escaped, "\\u{:04x}", c as u32);
            }
            c => escaped.push(c),
        }
    }
    escaped
}

fn strip_comments_and_strings(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0;

    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
        } else if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            out.push(' ');
        } else if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push(' ');
        } else {
            let ch = src[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

fn tokenize_words(src: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();

    for ch in src.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

fn is_valid_ident(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn splitmix64_determinism_and_range_bounds() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        let mut c = SplitMix64::new(43);

        for _ in 0..128 {
            let va = a.next_u64();
            let vb = b.next_u64();
            let vc = c.next_u64();
            assert_eq!(va, vb);
            assert_ne!(va, vc);
        }

        let mut ranged = SplitMix64::new(9_001);
        for _ in 0..256 {
            let v = ranged.next_range(-100, 100);
            assert!((-100..=100).contains(&v));
        }

        assert_eq!(ranged.next_range(7, 7), 7);
        assert_eq!(ranged.next_range(10, 2), 10);

        // Full i64 range must never overflow.
        let _full = ranged.next_range(i64::MIN, i64::MAX);
    }

    #[test]
    fn fault_schedule_is_deterministic_and_respects_rates() {
        let s1 = FaultSchedule::generate(12_345, 200, 1_500);
        let s2 = FaultSchedule::generate(12_345, 200, 1_500);
        assert_eq!(s1, s2);

        let zero = FaultSchedule::generate(12_345, 200, 0);
        assert_eq!(zero.total_faults(), 0);

        let always = FaultSchedule::generate(777, 128, 10_000);
        assert_eq!(always.total_faults(), 128);

        let mut saw_drop = false;
        let mut saw_skew = false;
        let mut saw_dup = false;
        let mut saw_pause = false;
        for fault in always.faults().values() {
            match fault {
                FaultKind::MessageDrop => saw_drop = true,
                FaultKind::ClockSkewMs(ms) => {
                    assert!((-5_000..=5_000).contains(ms));
                    saw_skew = true;
                }
                FaultKind::DuplicateDelivery => saw_dup = true,
                FaultKind::NodePauseMs(ms) => {
                    assert!((1..=2_000).contains(ms));
                    saw_pause = true;
                }
            }
        }
        assert!(saw_drop && saw_skew && saw_dup && saw_pause);
    }

    #[test]
    fn discover_targets_extracts_tests_and_designs_ignoring_comments_and_strings() {
        let src = r#"
            // fn test_commented_out() {}
            /* design CommentedDesign {} */
            const MSG: &str = "fn test_in_string() {} design StringDesign {}";

            design LedgerTransfer {
                fn apply() {}
            }

            pub fn test_ledger_conservation() {}
            fn helper_not_a_test() {}
            fn test_fault_replay() {}
            design SettlementVault {}
            fn test_ledger_conservation() {}
        "#;

        let targets = discover_test_and_design_targets(src);
        assert_eq!(
            targets,
            vec![
                "LedgerTransfer".to_string(),
                "test_ledger_conservation".to_string(),
                "test_fault_replay".to_string(),
                "SettlementVault".to_string(),
            ]
        );
    }

    #[test]
    fn multi_seed_conservation_dst_passes() {
        let cfg = DstConfig {
            initial_seed: 100,
            num_seeds: 32,
            steps_per_seed: 64,
            fault_rate_bps: 1_000,
        };

        let result = run_conservation_dst("ledger_conservation", &cfg, |prng, _step, fault| {
            let mut alice: i64 = 1_000;
            let mut bob: i64 = 1_000;
            let transfer = prng.next_range(0, 250);

            match fault {
                Some(FaultKind::MessageDrop) | Some(FaultKind::NodePauseMs(_)) => {
                    // Transfer aborted/paused cleanly; balances unchanged.
                }
                Some(FaultKind::DuplicateDelivery) => {
                    // Idempotency key deduplicates the second delivery.
                    alice -= transfer;
                    bob += transfer;
                }
                Some(FaultKind::ClockSkewMs(_)) | None => {
                    alice -= transfer;
                    bob += transfer;
                }
            }

            if alice + bob != 2_000 {
                return Err(format!(
                    "conservation violated: alice={alice}, bob={bob}, total={}",
                    alice + bob
                ));
            }
            Ok(())
        });

        assert!(result.passed);
        assert_eq!(result.seeds_run, 32);
        assert_eq!(result.failing_seed, None);
        assert_eq!(result.failure_reason, None);
        assert_eq!(result.repro_cmd, None);
    }

    #[test]
    fn intentional_bug_reproduces_identically_on_exact_failing_seed() {
        let cfg = DstConfig {
            initial_seed: 500,
            num_seeds: 128,
            steps_per_seed: 64,
            fault_rate_bps: 1_500,
        };

        let buggy_step = |prng: &mut SplitMix64, step: usize, fault: Option<FaultKind>| {
            let amount = prng.next_range(1, 500);
            if matches!(fault, Some(FaultKind::DuplicateDelivery)) && amount > 420 {
                return Err(format!(
                    "double-credit bug at step {step}: duplicate delivery of {amount}"
                ));
            }
            Ok(())
        };

        let first_run = run_conservation_dst("double_credit_invariant", &cfg, buggy_step);
        assert!(!first_run.passed);
        let failing_seed = first_run
            .failing_seed
            .expect("expected a failing seed for intentional bug");
        assert!(first_run.seeds_run >= 1 && first_run.seeds_run <= cfg.num_seeds);
        let expected_cmd =
            format!("giftc test --seed {failing_seed} --filter double_credit_invariant");
        assert_eq!(first_run.repro_cmd.as_deref(), Some(expected_cmd.as_str()));

        // Exact single-seed replay must reproduce the identical failure reason and repro_cmd.
        let replay_cfg = DstConfig::single_seed(failing_seed, cfg.steps_per_seed, cfg.fault_rate_bps);
        let replay = run_conservation_dst("double_credit_invariant", &replay_cfg, buggy_step);
        assert!(!replay.passed);
        assert_eq!(replay.seeds_run, 1);
        assert_eq!(replay.failing_seed, Some(failing_seed));
        assert_eq!(replay.failure_reason, first_run.failure_reason);
        assert_eq!(replay.repro_cmd, first_run.repro_cmd);
    }

    #[test]
    fn stateful_per_seed_replay_is_deterministic() {
        let cfg = DstConfig {
            initial_seed: 10,
            num_seeds: 32,
            steps_per_seed: 64,
            fault_rate_bps: 2_000,
        };

        let run_once = |run_cfg: &DstConfig| {
            let acc = RefCell::new(0i64);
            run_conservation_dst("stateful_replay", run_cfg, |prng, step, fault| {
                if step == 0 {
                    *acc.borrow_mut() = 0;
                }
                let delta = prng.next_range(1, 50);
                if matches!(fault, Some(FaultKind::ClockSkewMs(ms)) if ms < 0) {
                    *acc.borrow_mut() += delta;
                }
                if *acc.borrow() > 40 {
                    return Err(format!("drift exceeded at step {step}: {}", *acc.borrow()));
                }
                Ok(())
            })
        };

        let initial = run_once(&cfg);
        assert!(!initial.passed);
        let seed = initial.failing_seed.expect("expected failing seed");
        let replay = run_once(&DstConfig::single_seed(
            seed,
            cfg.steps_per_seed,
            cfg.fault_rate_bps,
        ));
        assert_eq!(replay.failing_seed, initial.failing_seed);
        assert_eq!(replay.failure_reason, initial.failure_reason);
        assert_eq!(replay.repro_cmd, initial.repro_cmd);
    }

    #[test]
    fn json_and_human_suite_reports_format_cleanly() {
        let pass_res = TestCaseResult {
            name: "test_conservation".to_string(),
            passed: true,
            seeds_run: 64,
            failing_seed: None,
            failure_reason: None,
            repro_cmd: None,
        };
        let fail_res = TestCaseResult {
            name: "test_double_spend".to_string(),
            passed: false,
            seeds_run: 5,
            failing_seed: Some(104),
            failure_reason: Some("violation \"balance\" \\ drift\nline2".to_string()),
            repro_cmd: Some("giftc test --seed 104 --filter test_double_spend".to_string()),
        };

        let report = DstSuiteReport::from_results(vec![pass_res, fail_res]);
        assert_eq!(report.total, 2);
        assert_eq!(report.passed, 1);
        assert_eq!(report.failed, 1);
        assert!(!report.all_passed());

        let json = report.to_json();
        assert!(json.starts_with('{') && json.ends_with('}'));
        assert!(json.contains("\"total\": 2"));
        assert!(json.contains("\"passed\": 1"));
        assert!(json.contains("\"failed\": 1"));
        assert!(json.contains("\"name\": \"test_conservation\""));
        assert!(json.contains("\"failing_seed\": null"));
        assert!(json.contains("\"failing_seed\": 104"));
        assert!(json.contains("\"failure_reason\": \"violation \\\"balance\\\" \\\\ drift\\nline2\""));
        assert!(json.contains("\"repro_cmd\": \"giftc test --seed 104 --filter test_double_spend\""));

        let summary = report.to_human_summary();
        assert!(summary.contains("DST Suite Summary: 1/2 passed, 1 failed"));
        assert!(summary.contains("[PASS] test_conservation (64 seeds)"));
        assert!(summary.contains("[FAIL] test_double_spend (seeds_run=5, failing_seed=104)"));
        assert!(summary.contains("repro:  giftc test --seed 104 --filter test_double_spend"));
    }
}
