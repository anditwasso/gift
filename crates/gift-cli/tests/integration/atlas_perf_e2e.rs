// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! Integration tests for the 24-diagram native SVG atlas, unified deep check, multi-file workspace build,
//! real user design DST, middleware port codegen, and zero-allocation performance benchmarks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn make_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gift_gate50_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn gate50_master_24_diagram_native_svg_atlas_and_multi_standard_exports() {
    let root = workspace_root();
    let demo_dir = root.join("examples/workspaces/vault_ledger");
    let out_dir = make_temp_dir("atlas24");

    let run = Command::new(giftc_bin())
        .args([
            "project",
            demo_dir.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run giftc project");
    assert!(
        run.status.success(),
        "giftc project failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );

    let html = std::fs::read_to_string(out_dir.join("engineering_graphs.html")).unwrap();
    let json = std::fs::read_to_string(out_dir.join("engineering_graphs.json")).unwrap();
    let mmd = std::fs::read_to_string(out_dir.join("engineering_graphs.mmd")).unwrap();
    let dot = std::fs::read_to_string(out_dir.join("engineering_graphs.dot")).unwrap();

    // Must render live inline <svg> vector diagrams directly in the HTML atlas (zero <script>)
    let svg_count = html.matches("<svg").count();
    assert!(
        svg_count >= 24,
        "expected >= 24 live inline <svg> diagrams in atlas, got {svg_count}"
    );
    assert!(!html.contains("<script"));
    assert!(json.contains("\"files_scanned\": 3") || json.contains("\"files_scanned\":3"));
    assert!(mmd.contains("mermaid"));
    assert!(dot.contains("digraph"));

    // Standard multi-domain companion files must be written alongside the atlas
    assert!(out_dir.join("c4_workspace.dsl").is_file());
    assert!(out_dir.join("petri_net.pnml").is_file());

    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn gate50_unified_deep_check_workspace_build_and_real_design_dst() {
    let root = workspace_root();
    let demo_dir = root.join("examples/workspaces/vault_ledger");
    let flat_ws_dir = make_temp_dir("flat_ws_src");
    std::fs::create_dir_all(flat_ws_dir.join("src")).unwrap();
    std::fs::write(
        flat_ws_dir.join("gift.toml"),
        "[package]\nname = \"v1_0_workspace_demo\"\nversion = \"1.0.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    // Workspace builder expects `module`/`use`/`fn`/`design` top-level declarations (not P-1 `bind` imports).
    std::fs::write(
        flat_ws_dir.join("src/ledger.gift"),
        "module ledger;\npub fn settled_credit(deposit: i64, fee: i64) -> i64 {\n    let gross = 100 + deposit;\n    return gross - fee;\n}\n",
    )
    .unwrap();
    std::fs::write(
        flat_ws_dir.join("src/vault.gift"),
        "module vault;\nuse ledger;\ndesign Vault {\n    state balance: i64 = 0;\n    on Deposit(amt: i64) when amt > 0 {\n        balance = balance + amt;\n    }\n    spec conserves balance >= 0;\n}\n",
    )
    .unwrap();
    std::fs::write(
        flat_ws_dir.join("src/main.gift"),
        "module app;\nuse ledger;\nuse vault;\npub fn main() -> i64 {\n    let gross = 100 + 250;\n    return gross - 15;\n}\n",
    )
    .unwrap();
    let demo_toml = flat_ws_dir.join("gift.toml");
    let demo_vault = demo_dir.join("src/vault.gift");
    let ws_vault = flat_ws_dir.join("src/vault.gift");

    // 1. Unified Deep Check + SARIF 2.1.0 via `giftc check --deep --sarif`
    let sarif_run = Command::new(giftc_bin())
        .args(["check", demo_vault.to_str().unwrap(), "--deep", "--sarif"])
        .output()
        .expect("run giftc check --deep --sarif");
    let sarif_stdout = String::from_utf8_lossy(&sarif_run.stdout);
    assert!(
        sarif_stdout.contains("\"version\": \"2.1.0\"") || sarif_stdout.contains("2.1.0"),
        "expected SARIF 2.1.0 output, got: {sarif_stdout}"
    );

    // 2. True Multi-File Workspace Build via `giftc build --workspace gift.toml`
    let ws_out = make_temp_dir("ws_build");
    let build_run = Command::new(giftc_bin())
        .args([
            "build",
            "--workspace",
            demo_toml.to_str().unwrap(),
            "--out",
            ws_out.to_str().unwrap(),
        ])
        .output()
        .expect("run giftc build --workspace");
    assert!(
        build_run.status.success(),
        "giftc build --workspace failed: {}",
        String::from_utf8_lossy(&build_run.stderr)
    );
    assert!(ws_out.join("Cargo.toml").is_file());
    assert!(ws_out.join("src/lib.rs").is_file());
    assert!(ws_out.join("target/gift_spans.bin").is_file());

    // 3. Real User Design DST (valid vault passes 100 seeds, buggy vault deterministically caught)
    let cfg = gift_v1_frontend::test_dst_runner::DstConfig {
        initial_seed: 2026_1125,
        num_seeds: 100,
        steps_per_seed: 32,
        fault_rate_bps: 1000,
    };
    let good_src = std::fs::read_to_string(&ws_vault).unwrap();
    let good_rep = gift_v1_frontend::real_design_dst::run_real_user_design_dst(&good_src, &cfg);
    assert_eq!(
        good_rep.failed, 0,
        "valid Vault must pass 100-seed real DST"
    );

    let buggy_src = r#"
        design LeakyVault {
            state balance: i64 = 100;
            on Drain(amt: i64) when amt > 0 {
                balance = balance - amt;
            }
            spec conserves balance >= 0;
        }
    "#;
    let bad_rep = gift_v1_frontend::real_design_dst::run_real_user_design_dst(buggy_src, &cfg);
    assert!(
        bad_rep.failed > 0,
        "buggy LeakyVault must be caught by real DST"
    );

    let _ = std::fs::remove_dir_all(&flat_ws_dir);
    let _ = std::fs::remove_dir_all(&ws_out);
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate50_extreme_perf_zero_alloc_rustc_opt3_benchmark_and_middleware_ports() {
    use gift_v1_frontend::middleware_trait_codegen::{
        EffectPortKind, ServiceBlueprint, generate_decoupled_service_rust,
    };
    use gift_v1_frontend::perf_zero_alloc_codegen::{
        PerfProfileConfig, audit_zero_alloc_hot_path, emit_extreme_release_cargo_profile,
        emit_zero_alloc_step_engine,
    };

    // 1. Middleware-decoupled Rust 2024 Service + SimAdapter + ProdHostAdapter generation
    let bp = ServiceBlueprint {
        service_name: "Treasury".to_string(),
        effects: BTreeSet::from([
            EffectPortKind::Db,
            EffectPortKind::Http,
            EffectPortKind::Queue,
            EffectPortKind::Clock,
        ]),
        operations: vec![(
            "settle_transfer".to_string(),
            vec![
                ("account_id".into(), "String".into()),
                ("amount".into(), "i128".into()),
            ],
            "Result<i128, PortError>".to_string(),
        )],
    };
    let gen_crate = generate_decoupled_service_rust(&bp);
    assert!(gen_crate.ports_rs.contains("pub trait DbPort"));
    assert!(gen_crate.service_rs.contains("TreasuryService"));
    assert!(gen_crate.sim_adapter_rs.contains("BTreeMap"));
    assert!(gen_crate.prod_adapter_rs.contains("catch_unwind"));

    // 2. Extreme-Performance Zero-Allocation Engine + Static Zero-Alloc Audit
    let profile = emit_extreme_release_cargo_profile(&PerfProfileConfig::extreme_release());
    assert!(profile.contains("opt-level = 3"));
    assert!(profile.contains("lto = \"fat\""));
    assert!(profile.contains("codegen-units = 1"));

    let engine_rs = emit_zero_alloc_step_engine(
        "UltraLedger",
        &[
            ("balance".into(), "i128".into()),
            ("escrow".into(), "i128".into()),
        ],
        &[
            ("Deposit".into(), "i128".into()),
            ("Lock".into(), "i128".into()),
        ],
    );
    audit_zero_alloc_hot_path(&engine_rs).expect("hot path must have zero heap allocations");

    // 3. Compile with live `rustc --edition 2024 -C opt-level=3` and benchmark 1,000,000 transitions!
    let bench_dir = make_temp_dir("perf_bench");
    let bench_rs = bench_dir.join("bench_main.rs");
    let bench_bin = bench_dir.join("bench_main");
    let harness = format!(
        "{engine_rs}\n\nfn main() {{\n    let mut engine = UltraLedgerState::zeroed();\n    engine.balance = 1_000_000_000;\n    let mut scratch = StepScratch::new();\n    let start = std::time::Instant::now();\n    for _ in 0..1_000_000_u64 {{\n        let _ = engine.step_in_place(Event::Deposit(1), &mut scratch);\n    }}\n    let elapsed_ns = start.elapsed().as_nanos();\n    println!(\"OK_1M_STEPS ns={{elapsed_ns}} balance={{}}\", engine.balance);\n}}\n"
    );
    std::fs::write(&bench_rs, harness).unwrap();

    let compile = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            bench_rs.to_str().unwrap(),
            "-o",
            bench_bin.to_str().unwrap(),
        ])
        .output()
        .expect("compile zero-alloc bench with rustc -O3");
    assert!(
        compile.status.success(),
        "rustc -O3 compile failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let t0 = Instant::now();
    let run = Command::new(&bench_bin)
        .output()
        .expect("run 1M-step bench");
    let wall_ms = t0.elapsed().as_millis();
    assert!(run.status.success());
    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(
        stdout.contains("OK_1M_STEPS"),
        "unexpected bench output: {stdout}"
    );
    assert!(
        wall_ms < 5_000,
        "1M zero-alloc steps took too long: {wall_ms}ms"
    );

    // 4. Verify Closures/HOF & Structured Concurrency lowering
    let hof = gift_v1_frontend::closures_hof_lowering::lower_hof_pipeline_to_rust(
        "items",
        &[gift_v1_frontend::closures_hof_lowering::HofOp::Filter(
            gift_v1_frontend::closures_hof_lowering::ClosureSpec {
                params: vec![("x".into(), "i64".into())],
                body_expr: "*x > 0".into(),
                captured_vars: BTreeMap::new(),
                is_pure: true,
            },
        )],
    )
    .expect("pure HOF pipeline lowers cleanly");
    assert!(hof.contains(".filter("));

    let conc = gift_v1_frontend::structured_concurrency_lowering::lower_concurrency_to_rust(
        &gift_v1_frontend::structured_concurrency_lowering::ConcurrencyBlock::Parallel {
            branches: vec![
                ("a".into(), "fetch_a()".into()),
                ("b".into(), "fetch_b()".into()),
            ],
        },
    );
    assert!(!conc.is_empty());

    let _ = std::fs::remove_dir_all(&bench_dir);
}
