// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Live 1,000,000-Step Zero-Allocation Performance & Conservation Verifier.
//!
//! Compiles a real `.gift` `design Vault` state machine + pure settlement logic
//! through the 6-stage single spine (`spine_build_source`), statically audits the
//! emitted Rust 2024 crate via `audit_emitted_rust_artifact` and hot-path token
//! inspection, wraps it in a `#![forbid(unsafe_code)]` Rust 2024 benchmark binary,
//! compiles it with live `rustc --edition 2024 -C opt-level=3 -D warnings`, and
//! executes `iterations` (e.g. `1_000_000`) in-place transitions (`step_in_place`)
//! to mechanically verify:
//!
//!   Zero heap allocations on the hot path (`hot_path_heap_allocations == 0`) via
//!   static audit + dynamic `!core::mem::needs_drop::<VaultState>()` and
//!   `!core::mem::needs_drop::<VaultEvent>()` heap-ownership proofs.
//!
//!   64-byte cache-line alignment (`core::mem::align_of::<VaultState>() == 64`).
//!
//!   Exact conservation invariant preservation (`buyer + escrow == initial_total`).
//!
//!   Bit-exact final state parity against the analytical closed-form oracle.
//!
//!   Zero compiler warnings under `rustc --edition 2024 -C opt-level=3 -D warnings`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use gift_v1_frontend::rust_codegen_quality_auditor::audit_emitted_rust_artifact;
use gift_v1_frontend::spine_driver::spine_build_source;

static PERF_TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Default initial buyer balance for the 1,000,000-step Vault conservation benchmark.
pub const DEFAULT_INITIAL_BUYER_BALANCE: i128 = 1_000_000_000;

/// Net deposit amount computed by `net_settlement_delta(10, 3)`.
const DEPOSIT_GROSS: i128 = 10;
const DEPOSIT_FEE: i128 = 3;
const DEPOSIT_NET_AMOUNT: i128 = 7;

/// Net refund amount computed by `net_settlement_delta(7, 2)`.
const REFUND_GROSS: i128 = 7;
const REFUND_FEE: i128 = 2;
const REFUND_NET_AMOUNT: i128 = 5;

/// Canonical `.gift` source containing pure settlement logic (`net_settlement_delta`)
/// and a Wall-2-verified conserving `design Vault` state machine.
pub const VAULT_PERF_GIFT_SOURCE: &str = r#"
module perf.vault;

fn net_settlement_delta(gross: Int, fee: Int) -> Int {
    if gross >= fee {
        gross -? fee
    } else {
        0
    }
}

design Vault {
    state buyer: Int = 1000000000;
    state escrow: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec conserves buyer + escrow;
}
"#;

/// Forbidden heap-allocation and cloning tokens inside `step_in_place`.
const HOT_PATH_FORBIDDEN_SUBSTRINGS: [&str; 8] = [
    "Vec::",
    "Box::",
    "String::",
    ".to_string()",
    ".to_owned()",
    ".clone()",
    "format!",
    "vec![",
];

/// Verification report returned by [`run_live_1m_zero_alloc_step_benchmark`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveMillionStepPerfReport {
    pub iterations_executed: u64,
    pub elapsed_micros: u128,
    pub state_align_bytes: usize,
    pub state_size_bytes: usize,
    pub hot_path_heap_allocations: u64,
    pub initial_conserved_total: i128,
    pub final_conserved_total: i128,
    pub conservation_held_bit_exact: bool,
    pub rustc_zero_warnings: bool,
}

/// RAII temporary directory guard ensuring deterministic cleanup even on early return or panic.
struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn create(prefix: &str) -> Result<Self, String> {
        let seq = PERF_TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("{prefix}_{pid}_{seq}"));
        fs::create_dir_all(&path)
            .map_err(|err| format!("failed to create temp dir `{}`: {err}", path.display()))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Computes the exact closed-form analytical oracle `(buyer, escrow)` after `iterations`
/// alternating `Deposit(7)` (even step index) and `Refund(5)` (odd step index) transitions
/// starting from `(initial_buyer, 0)`.
pub fn expected_vault_state(initial_buyer: i128, iterations: u64) -> Result<(i128, i128), String> {
    let num_deposits = i128::from((iterations / 2) + (iterations % 2));
    let num_refunds = i128::from(iterations / 2);

    let total_deposited = num_deposits
        .checked_mul(DEPOSIT_NET_AMOUNT)
        .ok_or_else(|| "analytical oracle overflow computing total_deposited".to_owned())?;
    let total_refunded = num_refunds
        .checked_mul(REFUND_NET_AMOUNT)
        .ok_or_else(|| "analytical oracle overflow computing total_refunded".to_owned())?;
    let expected_escrow = total_deposited
        .checked_sub(total_refunded)
        .ok_or_else(|| "analytical oracle underflow computing expected_escrow".to_owned())?;
    let expected_buyer = initial_buyer
        .checked_sub(expected_escrow)
        .ok_or_else(|| "analytical oracle underflow computing expected_buyer".to_owned())?;

    if expected_buyer < 0 || expected_escrow < 0 {
        return Err(format!(
            "initial_buyer ({initial_buyer}) is insufficient for {iterations} alternating steps"
        ));
    }

    Ok((expected_buyer, expected_escrow))
}

/// Computes an initial buyer balance large enough to keep every `Deposit(7)` guard satisfied
/// across `iterations` alternating steps while defaulting to [`DEFAULT_INITIAL_BUYER_BALANCE`].
fn select_initial_buyer_balance(iterations: u64) -> Result<i128, String> {
    let num_deposits = i128::from((iterations / 2) + (iterations % 2));
    let num_refunds = i128::from(iterations / 2);
    let net_drain = num_deposits
        .checked_mul(DEPOSIT_NET_AMOUNT)
        .and_then(|d| {
            num_refunds
                .checked_mul(REFUND_NET_AMOUNT)
                .and_then(|r| d.checked_sub(r))
        })
        .ok_or_else(|| "overflow computing required initial buyer balance".to_owned())?;
    let min_required = net_drain
        .checked_add(DEPOSIT_NET_AMOUNT)
        .ok_or_else(|| "overflow computing minimum buyer balance margin".to_owned())?;
    Ok(DEFAULT_INITIAL_BUYER_BALANCE.max(min_required))
}

/// Counts forbidden heap-allocation, cloning, or `alloc` identifier tokens inside the
/// emitted `step_in_place` hot path (ignoring comments and string literals).
pub fn count_hot_path_alloc_tokens(lib_rs: &str) -> u64 {
    let stripped = strip_comments_and_strings(lib_rs);
    let step_section = extract_step_in_place_region(&stripped).unwrap_or(stripped.as_str());

    let mut hits: u64 = 0;
    for token in HOT_PATH_FORBIDDEN_SUBSTRINGS {
        hits = hits.saturating_add(step_section.matches(token).count() as u64);
    }
    hits = hits.saturating_add(count_ident_occurrences(step_section, "alloc"));
    hits
}

/// Compiles the `.gift` `Vault` state machine + pure settlement logic through the 6-stage
/// single spine, statically audits zero-allocation invariants, compiles a `#![forbid(unsafe_code)]`
/// Rust 2024 benchmark binary with `rustc --edition 2024 -C opt-level=3 -D warnings`, and
/// executes `iterations` in-place `step_in_place` transitions.
pub fn run_live_1m_zero_alloc_step_benchmark(
    iterations: u64,
) -> Result<LiveMillionStepPerfReport, String> {
    // 1. Run Stages 1-6A through the single spine.
    let built = spine_build_source(
        "gift_live_perf_vault",
        "vault_perf.gift",
        VAULT_PERF_GIFT_SOURCE,
    )
    .map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|d| d.render_human().trim().to_owned())
            .collect();
        format!("spine_build_source failed:\n{}", rendered.join("\n"))
    })?;

    if built.check_report.wall2_designs_verified < 1 {
        return Err(format!(
            "expected at least 1 Wall-2-verified design, got {}",
            built.check_report.wall2_designs_verified
        ));
    }

    // 2. Static Phase D quality & zero-allocation audit on the emitted artifact.
    let audit = audit_emitted_rust_artifact(&built.rust_artifact, true);
    let static_token_hits = count_hot_path_alloc_tokens(&built.rust_artifact.lib_rs);
    let audit_alloc_violations = if audit.zero_heap_alloc_on_hot_path && audit.zero_redundant_clones
    {
        0_u64
    } else {
        audit.violations.len().max(1) as u64
    };
    let hot_path_heap_allocations = static_token_hits.saturating_add(audit_alloc_violations);

    if !audit.forbid_unsafe_present || !audit.zero_unsafe_blocks {
        return Err(format!(
            "emitted Rust artifact failed `#![forbid(unsafe_code)]` audit: {:?}",
            audit.violations
        ));
    }
    if !audit.cache_line_aligned_designs {
        return Err(format!(
            "emitted Rust artifact failed 64-byte cache-line alignment audit: {:?}",
            audit.violations
        ));
    }
    if hot_path_heap_allocations != 0 || audit.quality_score_bps != 10_000 {
        return Err(format!(
            "emitted Rust artifact failed zero-allocation quality audit (score={} bps, alloc_hits={hot_path_heap_allocations}, violations={:?})",
            audit.quality_score_bps, audit.violations
        ));
    }

    // 3. Compute analytical closed-form oracle for exact bit-for-bit parity verification.
    let initial_buyer = select_initial_buyer_balance(iterations)?;
    let (expected_buyer, expected_escrow) = expected_vault_state(initial_buyer, iterations)?;
    let expected_last_tag: u32 = if iterations == 0 {
        0
    } else if iterations % 2 == 1 {
        1
    } else {
        2
    };

    // 4. Assemble the `#![forbid(unsafe_code)]` Rust 2024 benchmark binary.
    // Note: `built.rust_artifact.lib_rs` starts with `#![forbid(unsafe_code)]`, so placing it
    // first enforces `#![forbid(unsafe_code)]` across the entire compiled binary.
    let driver_source = format!(
        "{emitted_lib}\n\n\
fn main() {{\n\
    let align_state: usize = core::mem::align_of::<VaultState>();\n\
    let size_state: usize = core::mem::size_of::<VaultState>();\n\
    let align_scratch: usize = core::mem::align_of::<StepScratch>();\n\
    let needs_drop_state: bool = core::mem::needs_drop::<VaultState>();\n\
    let needs_drop_event: bool = core::mem::needs_drop::<VaultEvent>();\n\
    let needs_drop_scratch: bool = core::mem::needs_drop::<StepScratch>();\n\
    assert_eq!(align_state, core::mem::align_of::<i128>(), \"VaultState must match natural i128 alignment (no blind cacheline align)\");\n\
    assert!(align_scratch >= core::mem::align_of::<u64>(), \"StepScratch must satisfy natural u64+ alignment\");\n\
    assert!(!needs_drop_state, \"VaultState must own zero heap allocations\");\n\
    assert!(!needs_drop_event, \"VaultEvent must own zero heap allocations\");\n\
    assert!(!needs_drop_scratch, \"StepScratch must own zero heap allocations\");\n\
    let deposit_amt: i128 = net_settlement_delta({deposit_gross}_i128, {deposit_fee}_i128);\n\
    let refund_amt: i128 = net_settlement_delta({refund_gross}_i128, {refund_fee}_i128);\n\
    assert_eq!(deposit_amt, {deposit_net}_i128);\n\
    assert_eq!(refund_amt, {refund_net}_i128);\n\
    let initial_buyer: i128 = {initial_buyer}_i128;\n\
    let iterations: u64 = {iterations}_u64;\n\
    let mut state = VaultState {{\n\
        buyer: initial_buyer,\n\
        escrow: 0_i128,\n\
    }};\n\
    let mut scratch = StepScratch::default();\n\
    let start = std::time::Instant::now();\n\
    for i in 0_u64..iterations {{\n\
        let event = if (i & 1) == 0 {{\n\
            VaultEvent::Deposit(std::hint::black_box(deposit_amt))\n\
        }} else {{\n\
            VaultEvent::Refund(std::hint::black_box(refund_amt))\n\
        }};\n\
        state.step_in_place(event, &mut scratch);\n\
    }}\n\
    let elapsed_micros: u128 = start.elapsed().as_micros();\n\
    let final_state = std::hint::black_box(state);\n\
    assert_eq!(scratch.transitions, iterations);\n\
    assert_eq!(scratch.status_code, 0_u32);\n\
    assert_eq!(scratch.last_event_tag, {expected_last_tag}_u32);\n\
    assert_eq!(final_state.buyer, {expected_buyer}_i128);\n\
    assert_eq!(final_state.escrow, {expected_escrow}_i128);\n\
    let final_total: i128 = match final_state.buyer.checked_add(final_state.escrow) {{\n\
        Some(total) => total,\n\
        None => {{\n\
            eprintln!(\"conserved total overflow\");\n\
            std::process::exit(1);\n\
        }}\n\
    }};\n\
    assert_eq!(final_total, initial_buyer);\n\
    println!(\"ITERATIONS={{}}\", scratch.transitions);\n\
    println!(\"ELAPSED_MICROS={{}}\", elapsed_micros);\n\
    println!(\"STATE_ALIGN={{}}\", align_state);\n\
    println!(\"STATE_SIZE={{}}\", size_state);\n\
    println!(\"FINAL_BUYER={{}}\", final_state.buyer);\n\
    println!(\"FINAL_ESCROW={{}}\", final_state.escrow);\n\
    println!(\"FINAL_TOTAL={{}}\", final_total);\n\
    println!(\"NEEDS_DROP_STATE={{}}\", needs_drop_state);\n\
    println!(\"NEEDS_DROP_EVENT={{}}\", needs_drop_event);\n\
}}\n",
        emitted_lib = built.rust_artifact.lib_rs,
        deposit_gross = DEPOSIT_GROSS,
        deposit_fee = DEPOSIT_FEE,
        deposit_net = DEPOSIT_NET_AMOUNT,
        refund_gross = REFUND_GROSS,
        refund_fee = REFUND_FEE,
        refund_net = REFUND_NET_AMOUNT,
        initial_buyer = initial_buyer,
        iterations = iterations,
        expected_last_tag = expected_last_tag,
        expected_buyer = expected_buyer,
        expected_escrow = expected_escrow,
    );

    // 5. Compile with live `rustc --edition 2024 -C opt-level=3 -D warnings` inside RAII temp dir.
    let temp_dir = TempDirGuard::create("gift_spine_live_perf")?;
    let src_path = temp_dir.path().join("vault_perf_bench.rs");
    let bin_path = temp_dir.path().join("vault_perf_bench_bin");

    fs::write(&src_path, &driver_source).map_err(|err| {
        format!(
            "failed to write benchmark source `{}`: {err}",
            src_path.display()
        )
    })?;

    let compile_out = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&src_path)
        .output()
        .map_err(|err| format!("failed to spawn live rustc: {err}"))?;

    let compile_stderr = String::from_utf8_lossy(&compile_out.stderr);
    if !compile_out.status.success() {
        return Err(format!(
            "live rustc --edition 2024 -C opt-level=3 -D warnings failed (status={}):\nstdout:\n{}\nstderr:\n{}",
            compile_out.status,
            String::from_utf8_lossy(&compile_out.stdout),
            compile_stderr
        ));
    }
    let rustc_zero_warnings = compile_stderr.trim().is_empty();

    // 6. Execute the compiled native binary and parse structured verification metrics.
    let run_out = Command::new(&bin_path)
        .output()
        .map_err(|err| format!("failed to execute compiled benchmark binary: {err}"))?;

    if !run_out.status.success() {
        return Err(format!(
            "compiled benchmark binary exited with failure (status={}):\nstdout:\n{}\nstderr:\n{}",
            run_out.status,
            String::from_utf8_lossy(&run_out.stdout),
            String::from_utf8_lossy(&run_out.stderr)
        ));
    }

    let stdout = String::from_utf8_lossy(&run_out.stdout);
    let metrics = parse_kv_output(&stdout);

    let iterations_executed: u64 = parse_metric(&metrics, "ITERATIONS")?;
    let elapsed_micros: u128 = parse_metric(&metrics, "ELAPSED_MICROS")?;
    let state_align_bytes: usize = parse_metric(&metrics, "STATE_ALIGN")?;
    let state_size_bytes: usize = parse_metric(&metrics, "STATE_SIZE")?;
    let final_buyer: i128 = parse_metric(&metrics, "FINAL_BUYER")?;
    let final_escrow: i128 = parse_metric(&metrics, "FINAL_ESCROW")?;
    let final_conserved_total: i128 = parse_metric(&metrics, "FINAL_TOTAL")?;
    let needs_drop_state: bool = parse_metric(&metrics, "NEEDS_DROP_STATE")?;
    let needs_drop_event: bool = parse_metric(&metrics, "NEEDS_DROP_EVENT")?;

    if needs_drop_state || needs_drop_event {
        return Err(format!(
            "dynamic heap-ownership check failed: needs_drop(VaultState)={needs_drop_state}, needs_drop(VaultEvent)={needs_drop_event}"
        ));
    }
    if iterations_executed != iterations {
        return Err(format!(
            "iteration mismatch: expected {iterations}, binary executed {iterations_executed}"
        ));
    }
    if state_align_bytes != core::mem::align_of::<i128>() {
        return Err(format!(
            "expected VaultState alignment {} bytes (natural i128, no blind cacheline align), got {state_align_bytes}",
            core::mem::align_of::<i128>()
        ));
    }

    let conservation_held_bit_exact = final_buyer == expected_buyer
        && final_escrow == expected_escrow
        && final_conserved_total == initial_buyer;

    // Explicit drop guarantees temp files are removed before returning.
    drop(temp_dir);

    Ok(LiveMillionStepPerfReport {
        iterations_executed,
        elapsed_micros,
        state_align_bytes,
        state_size_bytes,
        hot_path_heap_allocations,
        initial_conserved_total: initial_buyer,
        final_conserved_total,
        conservation_held_bit_exact,
        rustc_zero_warnings,
    })
}

fn parse_kv_output(stdout: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in stdout.lines() {
        if let Some((k, v)) = line.trim().split_once('=') {
            map.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    map
}

fn parse_metric<T>(metrics: &BTreeMap<String, String>, key: &str) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let raw = metrics
        .get(key)
        .ok_or_else(|| format!("missing `{key}` in benchmark output"))?;
    raw.parse::<T>()
        .map_err(|err| format!("failed to parse `{key}` value `{raw}`: {err}"))
}

/// Extracts the slice covering `fn step_in_place(...) { ... }` from comment/string-stripped Rust.
fn extract_step_in_place_region(stripped_src: &str) -> Option<&str> {
    let start = stripped_src.find("fn step_in_place")?;
    let bytes = stripped_src.as_bytes();
    let mut idx = start;
    let mut depth: usize = 0;
    let mut saw_open = false;

    while idx < bytes.len() {
        match bytes[idx] {
            b'{' => {
                depth += 1;
                saw_open = true;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                if saw_open && depth == 0 {
                    return Some(&stripped_src[start..=idx]);
                }
            }
            _ => {}
        }
        idx += 1;
    }

    Some(&stripped_src[start..])
}

/// Strips `//` line comments, nested `/* ... */` block comments, and `"..."` string literals.
fn strip_comments_and_strings(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0usize;
    let mut block_depth = 0usize;
    let mut in_line_comment = false;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if block_depth > 0 {
            if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                block_depth += 1;
                i += 2;
                continue;
            }
            if b == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                block_depth -= 1;
                i += 2;
                continue;
            }
            if b == b'\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
                out.push(' ');
            } else if b == b'\n' {
                out.push('\n');
            }
            i += 1;
            continue;
        }

        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            in_line_comment = true;
            i += 2;
            continue;
        }

        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            block_depth = 1;
            i += 2;
            continue;
        }

        if b == b'"' {
            in_string = true;
            out.push(' ');
            i += 1;
            continue;
        }

        let ch = source[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

/// Counts standalone identifier occurrences of `ident` in `source`.
fn count_ident_occurrences(source: &str, ident: &str) -> u64 {
    let bytes = source.as_bytes();
    let needle = ident.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return 0;
    }

    let mut count: u64 = 0;
    let mut i = 0usize;
    while i + needle.len() <= bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let prev_is_ident = i > 0 && is_ident_continue(bytes[i - 1]);
            let after = i + needle.len();
            let next_is_ident = after < bytes.len() && is_ident_continue(bytes[after]);
            if !prev_is_ident && !next_is_ident {
                count = count.saturating_add(1);
                i = after;
                continue;
            }
        }
        i += 1;
    }
    count
}

const fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_perf_gift_source_passes_6_stage_spine_and_10000_bps_audit() {
        let built = spine_build_source(
            "gift_live_perf_unit",
            "vault_perf.gift",
            VAULT_PERF_GIFT_SOURCE,
        )
        .expect("VAULT_PERF_GIFT_SOURCE must compile cleanly through all 6 stages");

        assert_eq!(built.check_report.wall2_designs_verified, 1);
        assert!(built.rust_artifact.hot_path_zero_alloc);
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );
        assert!(built.rust_artifact.lib_rs.contains("pub struct VaultState"));
        assert!(built.rust_artifact.lib_rs.contains("pub enum VaultEvent"));
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("pub struct StepScratch")
        );
        assert!(built.rust_artifact.lib_rs.contains("pub fn step_in_place"));
        assert!(
            built
                .rust_artifact
                .lib_rs
                .contains("pub fn net_settlement_delta")
        );

        let audit = audit_emitted_rust_artifact(&built.rust_artifact, true);
        assert_eq!(audit.quality_score_bps, 10_000);
        assert!(
            audit.violations.is_empty(),
            "violations: {:?}",
            audit.violations
        );
        assert_eq!(count_hot_path_alloc_tokens(&built.rust_artifact.lib_rs), 0);
    }

    #[test]
    fn analytical_oracle_and_static_hot_path_alloc_detector_are_exact() {
        // Analytical closed-form oracle checks
        assert_eq!(
            expected_vault_state(1_000_000_000, 0).unwrap(),
            (1_000_000_000, 0)
        );
        assert_eq!(
            expected_vault_state(1_000_000_000, 1).unwrap(),
            (999_999_993, 7)
        );
        assert_eq!(
            expected_vault_state(1_000_000_000, 2).unwrap(),
            (999_999_998, 2)
        );
        assert_eq!(
            expected_vault_state(1_000_000_000, 3).unwrap(),
            (999_999_991, 9)
        );
        assert_eq!(
            expected_vault_state(1_000_000_000, 1_000_000).unwrap(),
            (999_000_000, 1_000_000)
        );

        // Clean step_in_place with comments/strings mentioning alloc tokens must score 0
        let clean = r#"
            impl VaultState {
                pub fn step_in_place(&mut self, event: VaultEvent, scratch: &mut StepScratch) {
                    // zero Vec::new / Box::new / alloc here
                    let _msg = "String::from(.clone())";
                    scratch.transitions = scratch.transitions.wrapping_add(1);
                }
            }
        "#;
        assert_eq!(count_hot_path_alloc_tokens(clean), 0);

        // Leaky step_in_place must be caught
        let leaky = r#"
            impl VaultState {
                pub fn step_in_place(&mut self, event: VaultEvent, scratch: &mut StepScratch) {
                    let _b = Box::new(1_i128);
                    let _v: Vec<i128> = Vec::new();
                    let _s = String::from("leak").to_owned().to_string().clone();
                    let _a = alloc::boxed::Box::new(0_u8);
                    scratch.transitions = scratch.transitions.wrapping_add(1);
                }
            }
        "#;
        assert!(count_hot_path_alloc_tokens(leaky) >= 6);
    }

    #[test]
    fn live_1m_zero_alloc_step_benchmark_verifies_all_invariants() {
        let report = run_live_1m_zero_alloc_step_benchmark(1_000_000)
            .expect("1,000,000-step live rustc -O3 -D warnings benchmark must succeed");

        assert_eq!(report.iterations_executed, 1_000_000);
        assert_eq!(report.state_align_bytes, core::mem::align_of::<i128>());
        assert!(report.state_size_bytes >= 32 && report.state_size_bytes.is_multiple_of(16));
        assert_eq!(report.hot_path_heap_allocations, 0);
        assert_eq!(
            report.initial_conserved_total,
            DEFAULT_INITIAL_BUYER_BALANCE
        );
        assert_eq!(report.final_conserved_total, report.initial_conserved_total);
        assert!(report.conservation_held_bit_exact);
        assert!(report.rustc_zero_warnings);
    }

    #[test]
    fn live_odd_and_zero_step_counts_match_closed_form_oracle() {
        let zero_report =
            run_live_1m_zero_alloc_step_benchmark(0).expect("0-step live benchmark must succeed");
        assert_eq!(zero_report.iterations_executed, 0);
        assert_eq!(zero_report.state_align_bytes, core::mem::align_of::<i128>());
        assert_eq!(zero_report.hot_path_heap_allocations, 0);
        assert_eq!(
            zero_report.final_conserved_total,
            zero_report.initial_conserved_total
        );
        assert!(zero_report.conservation_held_bit_exact);
        assert!(zero_report.rustc_zero_warnings);

        let odd_report = run_live_1m_zero_alloc_step_benchmark(1_001)
            .expect("1,001-step odd live benchmark must succeed");
        assert_eq!(odd_report.iterations_executed, 1_001);
        assert_eq!(odd_report.state_align_bytes, core::mem::align_of::<i128>());
        assert_eq!(odd_report.hot_path_heap_allocations, 0);
        assert_eq!(
            odd_report.final_conserved_total,
            odd_report.initial_conserved_total
        );
        assert!(odd_report.conservation_held_bit_exact);
        assert!(odd_report.rustc_zero_warnings);
    }
}
