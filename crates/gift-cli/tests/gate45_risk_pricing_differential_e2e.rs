// @spec(SPEC-M5)
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use gift_cli::{cmd_build_legacy as cmd_build, cmd_check_legacy as cmd_check};

fn example_path(file_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/v1_0_programs")
        .join(file_name)
}

#[test]
fn gate45_risk_pricing_differential_1000_quotes_equivalence_and_monotonicity() {
    let source_path = example_path("11_risk_pricing_engine.gift");
    assert!(
        source_path.exists(),
        "expected risk pricing example program to exist at {}",
        source_path.display()
    );

    // 1. Verify RiskTier enum + Quote record + exhaustive match + Wall 2 conservation spec pass.
    let check_res = cmd_check(&source_path, false);
    assert!(
        check_res.is_ok(),
        "expected cmd_check(11_risk_pricing_engine.gift, false) to succeed, got Err({:?})",
        check_res.err()
    );

    // 2. Build Rust-0 output into an isolated temp directory.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate45_risk_pricing_diff_{}_{}",
        std::process::id(),
        nanos
    ));
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).expect("failed to clean stale temp output directory");
    }
    fs::create_dir_all(&out_dir).expect("failed to create temp output directory");

    let build_res = cmd_build(&source_path, &out_dir);
    assert!(
        build_res.is_ok(),
        "expected cmd_build(11_risk_pricing_engine.gift) to succeed, got Err({:?})",
        build_res.err()
    );

    let lib_rs_path = out_dir.join("src").join("lib.rs");
    assert!(
        lib_rs_path.exists(),
        "expected generated src/lib.rs at {}",
        lib_rs_path.display()
    );

    let generated_rust = fs::read_to_string(&lib_rs_path)
        .expect("failed to read generated src/lib.rs from cmd_build");

    // 3. Assert #![forbid(unsafe_code)] header is emitted in generated Rust-0 code.
    assert!(
        generated_rust.contains("#![forbid(unsafe_code)]"),
        "expected generated src/lib.rs to contain '#![forbid(unsafe_code)]', got:\n{}",
        generated_rust
    );

    // Strip crate-level inner #![forbid(unsafe_code)] lines so the generated code
    // can be embedded cleanly inside `mod gift_gen` under the combined binary's
    // own `#![forbid(unsafe_code)]` root attribute.
    let module_body: String = generated_rust
        .lines()
        .filter(|line| line.trim() != "#![forbid(unsafe_code)]")
        .collect::<Vec<_>>()
        .join("\n");

    let driver_src = format!(
        r#"#![forbid(unsafe_code)]

#[allow(dead_code)]
mod gift_gen {{
{module_body}
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefRiskTier {{
    Low,
    Medium,
    High,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RefQuote {{
    notional: i128,
    bps: i128,
    tier: RefRiskTier,
}}

fn ref_tier_surcharge(t: RefRiskTier) -> i128 {{
    match t {{
        RefRiskTier::Low => 0_i128,
        RefRiskTier::Medium => 25_i128,
        RefRiskTier::High => 100_i128,
    }}
}}

fn ref_total_cost(q: RefQuote) -> i128 {{
    q.notional
        .checked_mul(q.bps)
        .expect("ref checked_mul overflow")
        .checked_add(ref_tier_surcharge(q.tier))
        .expect("ref checked_add overflow")
}}

fn make_gift_tier(tier_sel: u64) -> gift_gen::RiskTier {{
    match tier_sel {{
        0 => gift_gen::RiskTier::Low,
        1 => gift_gen::RiskTier::Medium,
        _ => gift_gen::RiskTier::High,
    }}
}}

fn xorshift64(state: &mut u64) -> u64 {{
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}}

fn main() {{
    let mut rng_state: u64 = 0xD1B5_4A32_D192_ED03_u64;
    let mut equiv_passed: u64 = 0;
    let mut monotonic_passed: u64 = 0;

    for vector_idx in 0..1000_u64 {{
        let notional = (xorshift64(&mut rng_state) % 10_000_000) as i128;
        let bps = (xorshift64(&mut rng_state) % 10_000) as i128;
        let tier_sel = xorshift64(&mut rng_state) % 3;
        let delta_notional = (xorshift64(&mut rng_state) % 1_000_000) as i128;
        let delta_bps = (xorshift64(&mut rng_state) % 1_000) as i128;

        let ref_tier = match tier_sel {{
            0 => RefRiskTier::Low,
            1 => RefRiskTier::Medium,
            _ => RefRiskTier::High,
        }};

        let ref_surcharge = ref_tier_surcharge(ref_tier);
        let gift_surcharge = gift_gen::tier_surcharge(make_gift_tier(tier_sel));
        assert_eq!(
            gift_surcharge, ref_surcharge,
            "vector {{vector_idx}}: tier_surcharge mismatch"
        );

        let ref_cost = ref_total_cost(RefQuote {{
            notional,
            bps,
            tier: ref_tier,
        }});
        let gift_cost = gift_gen::total_cost(gift_gen::Quote {{
            notional,
            bps,
            tier: make_gift_tier(tier_sel),
        }});
        assert_eq!(
            gift_cost, ref_cost,
            "vector {{vector_idx}}: total_cost mismatch"
        );
        equiv_passed += 1;

        // Risk tier monotonicity: Low < Medium < High for identical (notional, bps).
        let gift_low = gift_gen::total_cost(gift_gen::Quote {{
            notional,
            bps,
            tier: gift_gen::RiskTier::Low,
        }});
        let gift_med = gift_gen::total_cost(gift_gen::Quote {{
            notional,
            bps,
            tier: gift_gen::RiskTier::Medium,
        }});
        let gift_high = gift_gen::total_cost(gift_gen::Quote {{
            notional,
            bps,
            tier: gift_gen::RiskTier::High,
        }});

        let ref_low = ref_total_cost(RefQuote {{
            notional,
            bps,
            tier: RefRiskTier::Low,
        }});
        let ref_med = ref_total_cost(RefQuote {{
            notional,
            bps,
            tier: RefRiskTier::Medium,
        }});
        let ref_high = ref_total_cost(RefQuote {{
            notional,
            bps,
            tier: RefRiskTier::High,
        }});

        assert_eq!(gift_low, ref_low, "vector {{vector_idx}}: Low tier mismatch");
        assert_eq!(gift_med, ref_med, "vector {{vector_idx}}: Medium tier mismatch");
        assert_eq!(gift_high, ref_high, "vector {{vector_idx}}: High tier mismatch");
        assert!(
            gift_low < gift_med && gift_med < gift_high,
            "vector {{vector_idx}}: risk tier monotonicity violated (low={{gift_low}}, med={{gift_med}}, high={{gift_high}})"
        );

        // Notional and bps monotonicity: non-negative increments never reduce total_cost.
        let gift_higher_notional = gift_gen::total_cost(gift_gen::Quote {{
            notional: notional + delta_notional,
            bps,
            tier: make_gift_tier(tier_sel),
        }});
        let gift_higher_bps = gift_gen::total_cost(gift_gen::Quote {{
            notional,
            bps: bps + delta_bps,
            tier: make_gift_tier(tier_sel),
        }});
        assert!(
            gift_higher_notional >= gift_cost,
            "vector {{vector_idx}}: notional monotonicity violated ({{gift_higher_notional}} < {{gift_cost}})"
        );
        assert!(
            gift_higher_bps >= gift_cost,
            "vector {{vector_idx}}: bps monotonicity violated ({{gift_higher_bps}} < {{gift_cost}})"
        );
        monotonic_passed += 1;
    }}

    assert_eq!(equiv_passed, 1000);
    assert_eq!(monotonic_passed, 1000);
    println!("DIFF_RISK_PRICING_1000_PASS");
}}
"#
    );

    let driver_rs_path = out_dir.join("diff_driver.rs");
    let bin_path = out_dir.join("diff_driver_bin");
    fs::write(&driver_rs_path, driver_src)
        .expect("failed to write combined differential driver Rust source");

    // 4. Compile combined differential binary with real `rustc --edition 2024`.
    let rustc_out = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("-o")
        .arg(&bin_path)
        .arg(&driver_rs_path)
        .output()
        .expect("failed to invoke rustc --edition 2024 on differential driver");

    assert!(
        rustc_out.status.success(),
        "rustc --edition 2024 failed to compile {} (status: {:?})\nstdout:\n{}\nstderr:\n{}",
        driver_rs_path.display(),
        rustc_out.status.code(),
        String::from_utf8_lossy(&rustc_out.stdout),
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    // 5. Execute the compiled native binary and assert exit 0 + DIFF_RISK_PRICING_1000_PASS.
    let run_out = Command::new(&bin_path)
        .output()
        .expect("failed to execute compiled differential equivalence binary");

    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    let run_stderr = String::from_utf8_lossy(&run_out.stderr);
    assert!(
        run_out.status.success(),
        "differential binary exited with non-zero status {:?}\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        run_stdout,
        run_stderr
    );
    assert!(
        run_stdout.contains("DIFF_RISK_PRICING_1000_PASS"),
        "expected differential binary stdout to contain 'DIFF_RISK_PRICING_1000_PASS', got:\n{}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&out_dir);
}
