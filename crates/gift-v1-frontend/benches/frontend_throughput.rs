#![forbid(unsafe_code)]
// @spec(BENCH-FRONTEND-01)

//! Zero-dependency throughput benchmark harness for the Gift P-1 Single-Spine
//! frontend (`spine_p1_check_source` and `spine_p1_build_source`).
//!
//! Design guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` + `gift_v1_frontend` (no external benchmark crate dependencies)
//! - Strictly deterministic integer fixed-point telemetry (no floating-point)
//! - Reproducible JSON and Markdown summary output

use gift_v1_frontend::spine_driver::{spine_p1_build_source, spine_p1_check_source};
use std::env;
use std::hint::black_box;
use std::time::Instant;

const DEFAULT_WARMUP_ROUNDS: usize = 8;
const DEFAULT_MEASURED_ITERS: usize = 64;
const BYTES_PER_MIB: u128 = 1_048_576;
const NS_PER_SEC: u128 = 1_000_000_000;

/// Representative multi-entity P-1 source exercising types, stateful `unit`
/// invariants (`always` / `keep` / `never`), bounded `for` loops, `check`
/// assertions, and branching arithmetic through Stages 1-6A.
const REPRESENTATIVE_P1_SOURCE: &str = r#"
type Order(id: Int, amount: Int)

type Transfer(from_id: Int, to_id: Int, gross: Int, fee: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

unit ClearingPool {
    reserve: Int = 100
    always reserve >= 0
    keep reserve >= old(reserve)
    never reserve < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}

fn net_transfer(t: Transfer) -> Int {
    bind base = 10 + 20
    for j in 0..4 {
        check j < 4
        bind weight = 2
    }
    when t.gross > t.fee {
        t.gross - t.fee
    } else {
        base
    }
}

fn compute_fee(o: Order) -> Int {
    bind min_fee = 5
    when o.amount > 100 {
        min_fee + 5
    } else {
        min_fee
    }
}
"#;

struct BenchStats {
    name: &'static str,
    warmup_rounds: usize,
    iterations: usize,
    source_bytes: usize,
    source_loc: usize,
    min_ns: u128,
    median_ns: u128,
    p95_ns: u128,
    max_ns: u128,
    mean_ns: u128,
    mib_per_sec_x100: u128,
    loc_per_sec: u128,
    emitted_rust0_bytes: usize,
    proof_erased_checks: usize,
    layout_padding_bytes_saved: usize,
    wall2_tag: String,
}

fn parse_env_usize(key: &str, default_val: usize) -> usize {
    match env::var(key) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(val) if val > 0 => val,
            _ => default_val,
        },
        Err(_) => default_val,
    }
}

fn count_non_empty_loc(source: &str) -> usize {
    let mut count = 0usize;
    for line in source.lines() {
        if !line.trim().is_empty() {
            count += 1;
        }
    }
    count
}

fn compute_median(sorted: &[u128]) -> u128 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2
    }
}

fn compute_p95(sorted: &[u128]) -> u128 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    let rank = (n * 95).div_ceil(100);
    let idx = rank.saturating_sub(1).min(n - 1);
    sorted[idx]
}

fn compute_stats(
    name: &'static str,
    warmup_rounds: usize,
    source_bytes: usize,
    source_loc: usize,
    mut samples_ns: Vec<u128>,
    emitted_rust0_bytes: usize,
    proof_erased_checks: usize,
    layout_padding_bytes_saved: usize,
    wall2_tag: String,
) -> BenchStats {
    samples_ns.sort_unstable();
    let iterations = samples_ns.len();
    let min_ns = samples_ns.first().copied().unwrap_or(0);
    let max_ns = samples_ns.last().copied().unwrap_or(0);
    let median_ns = compute_median(&samples_ns);
    let p95_ns = compute_p95(&samples_ns);
    let total_ns: u128 = samples_ns.iter().copied().sum();
    let mean_ns = if iterations > 0 {
        total_ns / (iterations as u128)
    } else {
        0
    };
    let denom_ns = median_ns.max(1);
    let mib_per_sec_x100 =
        ((source_bytes as u128) * NS_PER_SEC * 100) / (denom_ns * BYTES_PER_MIB);
    let loc_per_sec = ((source_loc as u128) * NS_PER_SEC) / denom_ns;

    BenchStats {
        name,
        warmup_rounds,
        iterations,
        source_bytes,
        source_loc,
        min_ns,
        median_ns,
        p95_ns,
        max_ns,
        mean_ns,
        mib_per_sec_x100,
        loc_per_sec,
        emitted_rust0_bytes,
        proof_erased_checks,
        layout_padding_bytes_saved,
        wall2_tag,
    }
}

fn format_x100(val_x100: u128) -> String {
    format!("{}.{:02}", val_x100 / 100, val_x100 % 100)
}

fn format_ns_as_us(ns: u128) -> String {
    let us_x100 = ns / 10;
    format_x100(us_x100)
}

fn escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn bench_spine_p1_check(
    module_name: &str,
    source: &str,
    warmup_rounds: usize,
    measured_iters: usize,
) -> BenchStats {
    let source_bytes = source.len();
    let source_loc = count_non_empty_loc(source);

    for _ in 0..warmup_rounds {
        let report = spine_p1_check_source(black_box(module_name), black_box(source))
            .expect("spine_p1_check_source warmup must succeed");
        black_box(report);
    }

    let mut samples_ns = Vec::with_capacity(measured_iters);
    let mut last_wall2_tag = String::new();
    let mut last_proof_erased = 0usize;
    let mut last_padding_saved = 0usize;

    for _ in 0..measured_iters {
        let start = Instant::now();
        let report = spine_p1_check_source(black_box(module_name), black_box(source))
            .expect("spine_p1_check_source iteration must succeed");
        let elapsed_ns = start.elapsed().as_nanos();
        samples_ns.push(elapsed_ns);
        last_wall2_tag = report.wall2_tag.clone();
        last_proof_erased = report.proof_erased_checks;
        last_padding_saved = report.layout_padding_bytes_saved;
        black_box(report);
    }

    assert!(
        !last_wall2_tag.is_empty(),
        "spine_p1_check_source must emit a non-empty Wall 2 tag"
    );

    compute_stats(
        "spine_p1_check_source",
        warmup_rounds,
        source_bytes,
        source_loc,
        samples_ns,
        0,
        last_proof_erased,
        last_padding_saved,
        last_wall2_tag,
    )
}

fn bench_spine_p1_build(
    module_name: &str,
    source: &str,
    warmup_rounds: usize,
    measured_iters: usize,
) -> BenchStats {
    let source_bytes = source.len();
    let source_loc = count_non_empty_loc(source);

    for _ in 0..warmup_rounds {
        let (report, rust0_src) = spine_p1_build_source(black_box(module_name), black_box(source))
            .expect("spine_p1_build_source warmup must succeed");
        black_box((report, rust0_src));
    }

    let mut samples_ns = Vec::with_capacity(measured_iters);
    let mut last_rust0_bytes = 0usize;
    let mut last_wall2_tag = String::new();
    let mut last_proof_erased = 0usize;
    let mut last_padding_saved = 0usize;

    for _ in 0..measured_iters {
        let start = Instant::now();
        let (report, rust0_src) = spine_p1_build_source(black_box(module_name), black_box(source))
            .expect("spine_p1_build_source iteration must succeed");
        let elapsed_ns = start.elapsed().as_nanos();
        samples_ns.push(elapsed_ns);
        last_rust0_bytes = rust0_src.len();
        last_wall2_tag = report.wall2_tag.clone();
        last_proof_erased = report.proof_erased_checks;
        last_padding_saved = report.layout_padding_bytes_saved;
        black_box((report, rust0_src));
    }

    assert!(
        last_rust0_bytes > 0,
        "spine_p1_build_source must emit non-empty Rust-0 output"
    );
    assert!(
        !last_wall2_tag.is_empty(),
        "spine_p1_build_source must emit a non-empty Wall 2 tag"
    );

    compute_stats(
        "spine_p1_build_source",
        warmup_rounds,
        source_bytes,
        source_loc,
        samples_ns,
        last_rust0_bytes,
        last_proof_erased,
        last_padding_saved,
        last_wall2_tag,
    )
}

fn render_json(results: &[BenchStats]) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"spec_id\": \"BENCH-FRONTEND-01\",\n");
    out.push_str("  \"harness\": \"frontend_throughput\",\n");
    out.push_str("  \"benchmarks\": [\n");
    for (idx, s) in results.iter().enumerate() {
        out.push_str("    {\n");
        out.push_str(&format!("      \"name\": \"{}\",\n", escape_json(s.name)));
        out.push_str(&format!("      \"warmup_rounds\": {},\n", s.warmup_rounds));
        out.push_str(&format!("      \"iterations\": {},\n", s.iterations));
        out.push_str(&format!("      \"source_bytes\": {},\n", s.source_bytes));
        out.push_str(&format!("      \"source_loc\": {},\n", s.source_loc));
        out.push_str(&format!("      \"min_ns\": {},\n", s.min_ns));
        out.push_str(&format!("      \"median_ns\": {},\n", s.median_ns));
        out.push_str(&format!("      \"p95_ns\": {},\n", s.p95_ns));
        out.push_str(&format!("      \"max_ns\": {},\n", s.max_ns));
        out.push_str(&format!("      \"mean_ns\": {},\n", s.mean_ns));
        out.push_str(&format!(
            "      \"mib_per_sec\": {},\n",
            format_x100(s.mib_per_sec_x100)
        ));
        out.push_str(&format!("      \"loc_per_sec\": {},\n", s.loc_per_sec));
        out.push_str(&format!(
            "      \"emitted_rust0_bytes\": {},\n",
            s.emitted_rust0_bytes
        ));
        out.push_str(&format!(
            "      \"proof_erased_checks\": {},\n",
            s.proof_erased_checks
        ));
        out.push_str(&format!(
            "      \"layout_padding_bytes_saved\": {},\n",
            s.layout_padding_bytes_saved
        ));
        out.push_str(&format!(
            "      \"wall2_tag\": \"{}\"\n",
            escape_json(&s.wall2_tag)
        ));
        if idx + 1 < results.len() {
            out.push_str("    },\n");
        } else {
            out.push_str("    }\n");
        }
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    out
}

fn render_markdown(results: &[BenchStats]) -> String {
    let mut out = String::new();
    out.push_str("## Gift P-1 Frontend Throughput Summary (`BENCH-FRONTEND-01`)\n\n");
    out.push_str("| Pipeline Stage | Warmup | Iters | Source Bytes | LOC | Median (us) | P95 (us) | MiB/s | LOC/s | Rust-0 Bytes |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
    for s in results {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            s.name,
            s.warmup_rounds,
            s.iterations,
            s.source_bytes,
            s.source_loc,
            format_ns_as_us(s.median_ns),
            format_ns_as_us(s.p95_ns),
            format_x100(s.mib_per_sec_x100),
            s.loc_per_sec,
            s.emitted_rust0_bytes,
        ));
    }
    out
}

fn main() {
    let warmup_rounds = parse_env_usize("GIFT_BENCH_WARMUP", DEFAULT_WARMUP_ROUNDS);
    let measured_iters = parse_env_usize("GIFT_BENCH_ITERS", DEFAULT_MEASURED_ITERS);

    let check_stats = bench_spine_p1_check(
        "bench_p1_clearing",
        REPRESENTATIVE_P1_SOURCE,
        warmup_rounds,
        measured_iters,
    );
    let build_stats = bench_spine_p1_build(
        "bench_p1_clearing",
        REPRESENTATIVE_P1_SOURCE,
        warmup_rounds,
        measured_iters,
    );

    assert_eq!(
        check_stats.wall2_tag, build_stats.wall2_tag,
        "Wall 2 certification tag must be identical across check and build stages"
    );

    let results = [check_stats, build_stats];
    let json_output = render_json(&results);
    let markdown_output = render_markdown(&results);

    println!("{json_output}");
    println!("{markdown_output}");
}
