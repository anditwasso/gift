// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(BENCH-FRONTEND-01)

//! Zero-dependency multi-scale throughput and scaling benchmark harness for the
//! Gift P-1 Single-Spine frontend (`spine_p1_check_source` and
//! `spine_p1_build_source`).
//!
//! Benchmarks deterministically generated valid P-1 `.gift` modules at `100`,
//! `1_000`, and `5_000` LOC (plus `examples/systems/raft_consensus_core.gift`
//! when present) so any superlinear / `O(N^2)` regressions surface immediately.
//!
//! Design guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + `gift_v1_frontend` (no external benchmark crate dependencies)
//!
//!   `std::hint::black_box` strictly inside timed windows; error handling outside
//!
//!   Strictly deterministic integer fixed-point statistics (median, IQR, MAD, P95, P99, LOC/sec)
//!
//!   Reproducible JSON and Markdown table output

use gift_v1_frontend::spine_driver::{spine_p1_build_source, spine_p1_check_source};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

const DEFAULT_WARMUP_ROUNDS: usize = 4;
const DEFAULT_MEASURED_ITERS_SMALL: usize = 32;
const DEFAULT_MEASURED_ITERS_MEDIUM: usize = 20;
const DEFAULT_MEASURED_ITERS_LARGE: usize = 12;
const BYTES_PER_MIB: u128 = 1_048_576;
const NS_PER_SEC: u128 = 1_000_000_000;

const SCALING_TIERS_LOC: [usize; 3] = [100, 1_000, 5_000];

/// Deterministically generates a valid non-financial P-1 22-keyword `.gift`
/// module with exactly `target_loc` non-empty lines, exercising `type` records,
/// stateful `unit` invariants (`always` / `keep` / `never` / `old`), bounded
/// `for` loops, `check` assertions, `bind` bindings, and `when`/`else` branches.
fn generate_p1_scaling_module(target_loc: usize) -> String {
    let mut out = String::with_capacity(target_loc.saturating_mul(36));
    let mut loc: usize = 0;
    let mut block_idx: usize = 0;

    // Seed header: 1 record + 1 stateful unit (7 non-empty lines)
    let _ = writeln!(
        out,
        "type TelemetryHeader(active: Bool, seq: Int, payload: Int, urgent: Bool)"
    );
    loc += 1;

    if target_loc >= 8 {
        let _ = writeln!(out, "unit CoreScheduler {{");
        let _ = writeln!(out, "    epoch: Int = 0");
        let _ = writeln!(out, "    always epoch >= 0");
        let _ = writeln!(out, "    keep epoch >= old(epoch)");
        let _ = writeln!(out, "    never epoch < 0");
        let _ = writeln!(out, "}}");
        loc += 6;
    }

    // Main deterministic blocks:
    // - Every 4th block adds a stateful `unit` (6 lines) + `type` (1 line) + `fn` (12 lines) = 19 lines
    // - Other blocks add `type` (1 line) + `fn` (12 lines) = 13 lines
    while loc < target_loc {
        let remaining = target_loc - loc;
        let include_unit = block_idx.is_multiple_of(4) && remaining >= 19;

        if include_unit {
            let _ = writeln!(out, "unit Channel{block_idx} {{");
            let _ = writeln!(out, "    depth: Int = 0");
            let _ = writeln!(out, "    always depth >= 0");
            let _ = writeln!(out, "    keep depth >= old(depth)");
            let _ = writeln!(out, "    never depth < 0");
            let _ = writeln!(out, "}}");
            loc += 6;
        }

        let rem_after_unit = target_loc - loc;
        if rem_after_unit >= 13 {
            let k1 = 10 + (block_idx % 17);
            let k2 = 20 + (block_idx % 13);
            let _ = writeln!(
                out,
                "type Frame{block_idx}(flag: Bool, value: Int, weight: Int)"
            );
            let _ = writeln!(
                out,
                "fn step_frame_{block_idx}(f: Frame{block_idx}) -> Int {{"
            );
            let _ = writeln!(out, "    bind base = {k1} + {k2}");
            let _ = writeln!(out, "    for slot in 0..4 {{");
            let _ = writeln!(out, "        check slot < 4");
            let _ = writeln!(out, "        bind stride = 1");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "    when f.value > f.weight {{");
            let _ = writeln!(out, "        f.value - f.weight");
            let _ = writeln!(out, "    }} else {{");
            let _ = writeln!(out, "        base");
            let _ = writeln!(out, "    }}");
            let _ = writeln!(out, "}}");
            loc += 13;
            block_idx += 1;
        } else {
            let _ = writeln!(out, "type PadRec{block_idx}(id: Int, metric: Int)");
            loc += 1;
            block_idx += 1;
        }
    }

    out
}

fn load_raft_example_if_present() -> Option<(String, String)> {
    let manifest_rel = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/systems/raft_consensus_core.gift");
    if let Ok(content) = fs::read_to_string(&manifest_rel) {
        return Some((
            "examples/systems/raft_consensus_core.gift".to_string(),
            content,
        ));
    }
    let cwd_rel = Path::new("examples/systems/raft_consensus_core.gift");
    if let Ok(content) = fs::read_to_string(cwd_rel) {
        return Some((
            "examples/systems/raft_consensus_core.gift".to_string(),
            content,
        ));
    }
    None
}

struct BenchStats {
    workload: String,
    stage: &'static str,
    warmup_rounds: usize,
    iterations: usize,
    source_bytes: usize,
    source_loc: usize,
    min_ns: u128,
    median_ns: u128,
    iqr_ns: u128,
    mad_ns: u128,
    p95_ns: u128,
    p99_ns: u128,
    max_ns: u128,
    mean_ns: u128,
    ns_per_loc: u128,
    mib_per_sec_x100: u128,
    loc_per_sec: u128,
    emitted_rust0_bytes: usize,
    proof_erased_checks: usize,
    layout_padding_bytes_saved: usize,
    wall2_tag: String,
}

fn parse_env_usize_opt(key: &str) -> Option<usize> {
    match env::var(key) {
        Ok(raw) => match raw.trim().parse::<usize>() {
            Ok(val) if val > 0 => Some(val),
            _ => None,
        },
        Err(_) => None,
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

fn compute_percentile(sorted: &[u128], pct: usize) -> u128 {
    let n = sorted.len();
    if n == 0 {
        return 0;
    }
    let rank = (n * pct).div_ceil(100);
    let idx = rank.saturating_sub(1).min(n - 1);
    sorted[idx]
}

fn compute_stats(
    workload: String,
    stage: &'static str,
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
    let q1_ns = compute_percentile(&samples_ns, 25);
    let q3_ns = compute_percentile(&samples_ns, 75);
    let iqr_ns = q3_ns.saturating_sub(q1_ns);
    let mut abs_devs: Vec<u128> = samples_ns
        .iter()
        .map(|&sample| sample.abs_diff(median_ns))
        .collect();
    abs_devs.sort_unstable();
    let mad_ns = compute_median(&abs_devs);
    let p95_ns = compute_percentile(&samples_ns, 95);
    let p99_ns = compute_percentile(&samples_ns, 99);
    let total_ns: u128 = samples_ns.iter().copied().sum();
    let mean_ns = if iterations > 0 {
        total_ns / (iterations as u128)
    } else {
        0
    };
    let denom_ns = median_ns.max(1);
    let loc_u128 = (source_loc as u128).max(1);
    let ns_per_loc = median_ns / loc_u128;
    let mib_per_sec_x100 = ((source_bytes as u128) * NS_PER_SEC * 100) / (denom_ns * BYTES_PER_MIB);
    let loc_per_sec = ((source_loc as u128) * NS_PER_SEC) / denom_ns;

    BenchStats {
        workload,
        stage,
        warmup_rounds,
        iterations,
        source_bytes,
        source_loc,
        min_ns,
        median_ns,
        iqr_ns,
        mad_ns,
        p95_ns,
        p99_ns,
        max_ns,
        mean_ns,
        ns_per_loc,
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
    format_x100(ns / 10)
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
    workload_label: &str,
    module_name: &str,
    source: &str,
    warmup_rounds: usize,
    measured_iters: usize,
) -> BenchStats {
    let source_bytes = source.len();
    let source_loc = count_non_empty_loc(source);

    for _ in 0..warmup_rounds {
        let res = black_box(spine_p1_check_source(
            black_box(module_name),
            black_box(source),
        ));
        if let Err(errs) = res {
            panic!("spine_p1_check_source warmup failed for `{workload_label}`: {errs:?}");
        }
    }

    let mut samples_ns = Vec::with_capacity(measured_iters);
    let mut last_wall2_tag = String::new();
    let mut last_proof_erased = 0usize;
    let mut last_padding_saved = 0usize;

    for _ in 0..measured_iters {
        let start = Instant::now();
        let res = black_box(spine_p1_check_source(
            black_box(module_name),
            black_box(source),
        ));
        let elapsed_ns = start.elapsed().as_nanos();
        samples_ns.push(elapsed_ns);

        let report = match res {
            Ok(r) => r,
            Err(errs) => {
                panic!("spine_p1_check_source iteration failed for `{workload_label}`: {errs:?}")
            }
        };
        last_wall2_tag = report.wall2_tag;
        last_proof_erased = report.proof_erased_checks;
        last_padding_saved = report.layout_padding_bytes_saved;
    }

    assert!(
        !last_wall2_tag.is_empty(),
        "spine_p1_check_source must emit a non-empty Wall 2 tag for `{workload_label}`"
    );

    compute_stats(
        workload_label.to_string(),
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
    workload_label: &str,
    module_name: &str,
    source: &str,
    warmup_rounds: usize,
    measured_iters: usize,
) -> BenchStats {
    let source_bytes = source.len();
    let source_loc = count_non_empty_loc(source);

    for _ in 0..warmup_rounds {
        let res = black_box(spine_p1_build_source(
            black_box(module_name),
            black_box(source),
        ));
        if let Err(errs) = res {
            panic!("spine_p1_build_source warmup failed for `{workload_label}`: {errs:?}");
        }
    }

    let mut samples_ns = Vec::with_capacity(measured_iters);
    let mut last_rust0_bytes = 0usize;
    let mut last_wall2_tag = String::new();
    let mut last_proof_erased = 0usize;
    let mut last_padding_saved = 0usize;

    for _ in 0..measured_iters {
        let start = Instant::now();
        let res = black_box(spine_p1_build_source(
            black_box(module_name),
            black_box(source),
        ));
        let elapsed_ns = start.elapsed().as_nanos();
        samples_ns.push(elapsed_ns);

        let (report, rust0_src) = match res {
            Ok(pair) => pair,
            Err(errs) => {
                panic!("spine_p1_build_source iteration failed for `{workload_label}`: {errs:?}")
            }
        };
        last_rust0_bytes = rust0_src.len();
        last_wall2_tag = report.wall2_tag;
        last_proof_erased = report.proof_erased_checks;
        last_padding_saved = report.layout_padding_bytes_saved;
    }

    assert!(
        last_rust0_bytes > 0,
        "spine_p1_build_source must emit non-empty Rust-0 output for `{workload_label}`"
    );
    assert!(
        !last_wall2_tag.is_empty(),
        "spine_p1_build_source must emit a non-empty Wall 2 tag for `{workload_label}`"
    );

    compute_stats(
        workload_label.to_string(),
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

fn render_json(
    results: &[BenchStats],
    check_scaling_ratio_x100: u128,
    build_scaling_ratio_x100: u128,
) -> String {
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"spec_id\": \"BENCH-FRONTEND-01\",\n");
    out.push_str("  \"harness\": \"frontend_throughput\",\n");
    out.push_str("  \"scaling_linearity\": {\n");
    let _ = writeln!(
        out,
        "    \"check_5000_vs_100_ns_per_loc_ratio\": {},",
        format_x100(check_scaling_ratio_x100)
    );
    let _ = writeln!(
        out,
        "    \"build_5000_vs_100_ns_per_loc_ratio\": {}",
        format_x100(build_scaling_ratio_x100)
    );
    out.push_str("  },\n");
    out.push_str("  \"benchmarks\": [\n");
    for (idx, s) in results.iter().enumerate() {
        out.push_str("    {\n");
        let _ = writeln!(out, "      \"workload\": \"{}\",", escape_json(&s.workload));
        let _ = writeln!(out, "      \"stage\": \"{}\",", escape_json(s.stage));
        let _ = writeln!(out, "      \"warmup_rounds\": {},", s.warmup_rounds);
        let _ = writeln!(out, "      \"iterations\": {},", s.iterations);
        let _ = writeln!(out, "      \"source_bytes\": {},", s.source_bytes);
        let _ = writeln!(out, "      \"source_loc\": {},", s.source_loc);
        let _ = writeln!(out, "      \"min_ns\": {},", s.min_ns);
        let _ = writeln!(out, "      \"median_ns\": {},", s.median_ns);
        let _ = writeln!(out, "      \"iqr_ns\": {},", s.iqr_ns);
        let _ = writeln!(out, "      \"mad_ns\": {},", s.mad_ns);
        let _ = writeln!(out, "      \"p95_ns\": {},", s.p95_ns);
        let _ = writeln!(out, "      \"p99_ns\": {},", s.p99_ns);
        let _ = writeln!(out, "      \"max_ns\": {},", s.max_ns);
        let _ = writeln!(out, "      \"mean_ns\": {},", s.mean_ns);
        let _ = writeln!(out, "      \"ns_per_loc\": {},", s.ns_per_loc);
        let _ = writeln!(
            out,
            "      \"mib_per_sec\": {},",
            format_x100(s.mib_per_sec_x100)
        );
        let _ = writeln!(out, "      \"loc_per_sec\": {},", s.loc_per_sec);
        let _ = writeln!(
            out,
            "      \"emitted_rust0_bytes\": {},",
            s.emitted_rust0_bytes
        );
        let _ = writeln!(
            out,
            "      \"proof_erased_checks\": {},",
            s.proof_erased_checks
        );
        let _ = writeln!(
            out,
            "      \"layout_padding_bytes_saved\": {},",
            s.layout_padding_bytes_saved
        );
        let _ = writeln!(
            out,
            "      \"wall2_tag\": \"{}\"",
            escape_json(&s.wall2_tag)
        );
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

fn render_markdown(
    results: &[BenchStats],
    check_scaling_ratio_x100: u128,
    build_scaling_ratio_x100: u128,
) -> String {
    let mut out = String::new();
    out.push_str("## Gift P-1 Multi-Scale Frontend Throughput Summary (`BENCH-FRONTEND-01`)\n\n");
    out.push_str("| Workload | Stage | LOC | Iters | Median (us) | IQR (us) | MAD (us) | P95 (us) | P99 (us) | LOC/s | MiB/s | Rust-0 B |\n");
    out.push_str(
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for s in results {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            s.workload,
            s.stage,
            s.source_loc,
            s.iterations,
            format_ns_as_us(s.median_ns),
            format_ns_as_us(s.iqr_ns),
            format_ns_as_us(s.mad_ns),
            format_ns_as_us(s.p95_ns),
            format_ns_as_us(s.p99_ns),
            s.loc_per_sec,
            format_x100(s.mib_per_sec_x100),
            s.emitted_rust0_bytes,
        );
    }
    let _ = writeln!(
        out,
        "\n- Scaling linearity (`ns/LOC` at `5_000` LOC / `100` LOC): check={}x, build={}x",
        format_x100(check_scaling_ratio_x100),
        format_x100(build_scaling_ratio_x100),
    );
    out
}

fn default_iters_for_loc(loc: usize, env_override: Option<usize>) -> usize {
    if let Some(iters) = env_override {
        return iters;
    }
    if loc >= 4_000 {
        DEFAULT_MEASURED_ITERS_LARGE
    } else if loc >= 1_000 {
        DEFAULT_MEASURED_ITERS_MEDIUM
    } else {
        DEFAULT_MEASURED_ITERS_SMALL
    }
}

fn main() {
    let warmup_rounds = parse_env_usize_opt("GIFT_BENCH_WARMUP").unwrap_or(DEFAULT_WARMUP_ROUNDS);
    let env_iters = parse_env_usize_opt("GIFT_BENCH_ITERS");

    let mut results: Vec<BenchStats> = Vec::with_capacity(8);
    let mut check_100_ns_per_loc: u128 = 1;
    let mut check_5000_ns_per_loc: u128 = 1;
    let mut build_100_ns_per_loc: u128 = 1;
    let mut build_5000_ns_per_loc: u128 = 1;

    for &target_loc in &SCALING_TIERS_LOC {
        let source = generate_p1_scaling_module(target_loc);
        let actual_loc = count_non_empty_loc(&source);
        assert_eq!(
            actual_loc, target_loc,
            "deterministic P-1 scaling generator must match exact target LOC"
        );

        let label = format!("synthetic_{target_loc}_loc");
        let module_name = format!("bench_p1_scale_{target_loc}");
        let iters = default_iters_for_loc(target_loc, env_iters);

        let check_stats = bench_spine_p1_check(&label, &module_name, &source, warmup_rounds, iters);
        let build_stats = bench_spine_p1_build(&label, &module_name, &source, warmup_rounds, iters);

        assert_eq!(
            check_stats.wall2_tag, build_stats.wall2_tag,
            "Wall 2 certification tag must match across check and build for `{label}`"
        );

        if target_loc == 100 {
            check_100_ns_per_loc = check_stats.ns_per_loc.max(1);
            build_100_ns_per_loc = build_stats.ns_per_loc.max(1);
        } else if target_loc == 5_000 {
            check_5000_ns_per_loc = check_stats.ns_per_loc.max(1);
            build_5000_ns_per_loc = build_stats.ns_per_loc.max(1);
        }

        results.push(check_stats);
        results.push(build_stats);
    }

    if let Some((raft_path, raft_source)) = load_raft_example_if_present() {
        let raft_loc = count_non_empty_loc(&raft_source);
        let iters = default_iters_for_loc(raft_loc, env_iters);
        if spine_p1_check_source("raft_consensus_core", &raft_source).is_ok()
            && spine_p1_build_source("raft_consensus_core", &raft_source).is_ok()
        {
            let raft_check = bench_spine_p1_check(
                &raft_path,
                "raft_consensus_core",
                &raft_source,
                warmup_rounds,
                iters,
            );
            let raft_build = bench_spine_p1_build(
                &raft_path,
                "raft_consensus_core",
                &raft_source,
                warmup_rounds,
                iters,
            );
            assert_eq!(
                raft_check.wall2_tag, raft_build.wall2_tag,
                "Wall 2 certification tag must match across check and build for `{raft_path}`"
            );
            results.push(raft_check);
            results.push(raft_build);
        }
    }

    let check_scaling_ratio_x100 = (check_5000_ns_per_loc * 100) / check_100_ns_per_loc.max(1);
    let build_scaling_ratio_x100 = (build_5000_ns_per_loc * 100) / build_100_ns_per_loc.max(1);

    let json_output = render_json(&results, check_scaling_ratio_x100, build_scaling_ratio_x100);
    let markdown_output =
        render_markdown(&results, check_scaling_ratio_x100, build_scaling_ratio_x100);

    println!("{json_output}");
    println!("{markdown_output}");
}
