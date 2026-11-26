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
fn gate42_rejects_non_exhaustive_match() {
    let path = example_path("08_reject_non_exhaustive_match.gift");
    assert!(
        path.exists(),
        "expected negative example program to exist at {}",
        path.display()
    );

    let err = cmd_check(&path, false).expect_err(
        "expected cmd_check(08_reject_non_exhaustive_match.gift, false) to fail with E-PAT-NON-EXHAUSTIVE",
    );
    assert!(
        err.contains("E-PAT-NON-EXHAUSTIVE"),
        "expected error for 08_reject_non_exhaustive_match.gift to contain 'E-PAT-NON-EXHAUSTIVE', got:\n{}",
        err
    );
}

#[test]
fn gate42_real_ledger_wall2_check_and_differential_rust_equivalence() {
    let source_path = example_path("07_real_ledger_engine.gift");
    assert!(
        source_path.exists(),
        "expected ledger example program to exist at {}",
        source_path.display()
    );

    // 1. Verify Record + Enum + Exhaustive Match + Wall 2 GFC1 conservation proof all pass.
    let check_res = cmd_check(&source_path, false);
    assert!(
        check_res.is_ok(),
        "expected cmd_check(07_real_ledger_engine.gift, false) to succeed, got Err({:?})",
        check_res.err()
    );

    // 2. Build Rust-0 output into an isolated temp directory.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate42_diff_{}_{}",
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
        "expected cmd_build(07_real_ledger_engine.gift) to succeed, got Err({:?})",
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
    // own `#![forbid(unsafe_code)]` root attribute (avoiding any `fn main` clash).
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
struct RefLedger {{
    from_bal: i128,
    to_bal: i128,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefTxKind {{
    Transfer,
    Fee,
    Refund,
}}

fn ref_effective_delta(kind: RefTxKind, amt: i128) -> i128 {{
    match kind {{
        RefTxKind::Transfer => amt,
        RefTxKind::Fee => amt.checked_add(5_i128).expect("ref checked_add overflow"),
        RefTxKind::Refund => 0_i128.checked_sub(amt).expect("ref checked_sub overflow"),
    }}
}}

fn ref_apply_tx(l: RefLedger, kind: RefTxKind, amt: i128) -> RefLedger {{
    let d = ref_effective_delta(kind, amt);
    let nf = l.from_bal.checked_sub(d).expect("ref checked_sub overflow");
    let nt = l.to_bal.checked_add(d).expect("ref checked_add overflow");
    RefLedger {{
        from_bal: nf,
        to_bal: nt,
    }}
}}

fn ref_total_supply(l: RefLedger) -> i128 {{
    l.from_bal
        .checked_add(l.to_bal)
        .expect("ref checked_add overflow")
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
    let mut rng_state: u64 = 0x9E37_79B9_7F4A_7C15_u64;
    let mut equiv_passed: u64 = 0;
    let mut conserved_passed: u64 = 0;

    for vector_idx in 0..1000_u64 {{
        let from_bal = ((xorshift64(&mut rng_state) % 1_000_000_000) as i128) - 500_000_000_i128;
        let to_bal = ((xorshift64(&mut rng_state) % 1_000_000_000) as i128) - 500_000_000_i128;
        let kind_sel = xorshift64(&mut rng_state) % 3;
        let amt = ((xorshift64(&mut rng_state) % 100_000_000) as i128) - 50_000_000_i128;

        let (ref_kind, gift_kind) = match kind_sel {{
            0 => (RefTxKind::Transfer, gift_gen::TxKind::Transfer),
            1 => (RefTxKind::Fee, gift_gen::TxKind::Fee),
            _ => (RefTxKind::Refund, gift_gen::TxKind::Refund),
        }};

        let ref_before = RefLedger {{ from_bal, to_bal }};
        let ref_before_supply = ref_total_supply(ref_before);
        let ref_after = ref_apply_tx(ref_before, ref_kind, amt);
        let ref_after_supply = ref_total_supply(ref_after);

        let gift_before_supply = gift_gen::total_supply(gift_gen::Ledger {{ from_bal, to_bal }});
        let gift_after = gift_gen::apply_tx(
            gift_gen::Ledger {{ from_bal, to_bal }},
            gift_kind,
            amt,
        );
        let gift_after_from = gift_after.from_bal;
        let gift_after_to = gift_after.to_bal;
        let gift_after_supply = gift_gen::total_supply(gift_after);

        assert_eq!(
            gift_after_from, ref_after.from_bal,
            "vector {{vector_idx}}: from_bal mismatch"
        );
        assert_eq!(
            gift_after_to, ref_after.to_bal,
            "vector {{vector_idx}}: to_bal mismatch"
        );
        assert_eq!(
            gift_after_supply, ref_after_supply,
            "vector {{vector_idx}}: total_supply mismatch"
        );
        equiv_passed += 1;

        assert_eq!(
            gift_after_supply, gift_before_supply,
            "vector {{vector_idx}}: gift conservation violated"
        );
        assert_eq!(
            ref_after_supply, ref_before_supply,
            "vector {{vector_idx}}: reference conservation violated"
        );
        conserved_passed += 1;
    }}

    assert_eq!(equiv_passed, 1000);
    assert_eq!(conserved_passed, 1000);
    println!("DIFF_EQUIV_1000_PASS");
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

    // 5. Execute the compiled native binary and assert exit 0 + DIFF_EQUIV_1000_PASS.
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
        run_stdout.contains("DIFF_EQUIV_1000_PASS"),
        "expected differential binary stdout to contain 'DIFF_EQUIV_1000_PASS', got:\n{}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&out_dir);
}
