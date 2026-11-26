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
fn gate43_escrow_quota_wall2_check_and_differential_rust_equivalence() {
    let source_path = example_path("09_escrow_quota_engine.gift");
    assert!(
        source_path.exists(),
        "expected escrow quota example program to exist at {}",
        source_path.display()
    );

    // 1. Verify Record + Enum + Exhaustive Match + If/Else + Wall 2 GFC1 spec all pass.
    let check_res = cmd_check(&source_path, false);
    assert!(
        check_res.is_ok(),
        "expected cmd_check(09_escrow_quota_engine.gift, false) to succeed, got Err({:?})",
        check_res.err()
    );

    // 2. Build Rust-0 output into an isolated temp directory.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate43_escrow_diff_{}_{}",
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
        "expected cmd_build(09_escrow_quota_engine.gift) to succeed, got Err({:?})",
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
struct RefQuota {{
    rights: i128,
    spent: i128,
}}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefQuotaOp {{
    Spend,
    Refund,
    TopUp,
}}

fn ref_available(q: RefQuota) -> i128 {{
    q.rights
        .checked_sub(q.spent)
        .expect("ref checked_sub overflow")
}}

fn ref_apply_quota(q: RefQuota, op: RefQuotaOp, amt: i128) -> RefQuota {{
    let avail = ref_available(q);
    match op {{
        RefQuotaOp::Spend => {{
            if amt > 0_i128 {{
                if amt <= avail {{
                    RefQuota {{
                        rights: q.rights,
                        spent: q.spent.checked_add(amt).expect("ref checked_add overflow"),
                    }}
                }} else {{
                    RefQuota {{
                        rights: q.rights,
                        spent: q.spent,
                    }}
                }}
            }} else {{
                RefQuota {{
                    rights: q.rights,
                    spent: q.spent,
                }}
            }}
        }}
        RefQuotaOp::Refund => {{
            if amt > 0_i128 {{
                if amt <= q.spent {{
                    RefQuota {{
                        rights: q.rights,
                        spent: q.spent.checked_sub(amt).expect("ref checked_sub overflow"),
                    }}
                }} else {{
                    RefQuota {{
                        rights: q.rights,
                        spent: q.spent,
                    }}
                }}
            }} else {{
                RefQuota {{
                    rights: q.rights,
                    spent: q.spent,
                }}
            }}
        }}
        RefQuotaOp::TopUp => {{
            if amt > 0_i128 {{
                RefQuota {{
                    rights: q.rights.checked_add(amt).expect("ref checked_add overflow"),
                    spent: q.spent,
                }}
            }} else {{
                RefQuota {{
                    rights: q.rights,
                    spent: q.spent,
                }}
            }}
        }}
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
    let mut nonneg_passed: u64 = 0;

    for vector_idx in 0..1000_u64 {{
        let rights = (xorshift64(&mut rng_state) % 1_000_000_000) as i128;
        let spent = if rights == 0_i128 {{
            0_i128
        }} else {{
            (xorshift64(&mut rng_state) % ((rights as u64) + 1)) as i128
        }};
        let op_sel = xorshift64(&mut rng_state) % 3;
        let amt = ((xorshift64(&mut rng_state) % 1_200_000_000) as i128) - 200_000_000_i128;

        let (ref_op, gift_op) = match op_sel {{
            0 => (RefQuotaOp::Spend, gift_gen::QuotaOp::Spend),
            1 => (RefQuotaOp::Refund, gift_gen::QuotaOp::Refund),
            _ => (RefQuotaOp::TopUp, gift_gen::QuotaOp::TopUp),
        }};

        let ref_before = RefQuota {{ rights, spent }};
        let ref_after = ref_apply_quota(ref_before, ref_op, amt);
        let ref_after_avail = ref_available(ref_after);

        let gift_after = gift_gen::apply_quota(
            gift_gen::Quota {{ rights, spent }},
            gift_op,
            amt,
        );
        let gift_after_rights = gift_after.rights;
        let gift_after_spent = gift_after.spent;
        let gift_after_avail = gift_gen::available(gift_after);

        assert_eq!(
            gift_after_rights, ref_after.rights,
            "vector {{vector_idx}}: rights mismatch"
        );
        assert_eq!(
            gift_after_spent, ref_after.spent,
            "vector {{vector_idx}}: spent mismatch"
        );
        assert_eq!(
            gift_after_avail, ref_after_avail,
            "vector {{vector_idx}}: available mismatch"
        );
        equiv_passed += 1;

        assert!(
            gift_after_avail >= 0_i128,
            "vector {{vector_idx}}: gift non-negative available invariant violated ({{gift_after_avail}})"
        );
        assert!(
            ref_after_avail >= 0_i128,
            "vector {{vector_idx}}: reference non-negative available invariant violated ({{ref_after_avail}})"
        );
        assert!(
            gift_after_spent >= 0_i128,
            "vector {{vector_idx}}: gift spent became negative ({{gift_after_spent}})"
        );
        nonneg_passed += 1;
    }}

    assert_eq!(equiv_passed, 1000);
    assert_eq!(nonneg_passed, 1000);
    println!("ESCROW_DIFF_EQUIV_1000_PASS");
}}
"#
    );

    let driver_rs_path = out_dir.join("escrow_diff_driver.rs");
    let bin_path = out_dir.join("escrow_diff_driver_bin");
    fs::write(&driver_rs_path, driver_src)
        .expect("failed to write combined escrow differential driver Rust source");

    // 4. Compile combined differential binary with real `rustc --edition 2024`.
    let rustc_out = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("-o")
        .arg(&bin_path)
        .arg(&driver_rs_path)
        .output()
        .expect("failed to invoke rustc --edition 2024 on escrow differential driver");

    assert!(
        rustc_out.status.success(),
        "rustc --edition 2024 failed to compile {} (status: {:?})\nstdout:\n{}\nstderr:\n{}",
        driver_rs_path.display(),
        rustc_out.status.code(),
        String::from_utf8_lossy(&rustc_out.stdout),
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    // 5. Execute the compiled native binary and assert exit 0 + ESCROW_DIFF_EQUIV_1000_PASS.
    let run_out = Command::new(&bin_path)
        .output()
        .expect("failed to execute compiled escrow differential equivalence binary");

    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    let run_stderr = String::from_utf8_lossy(&run_out.stderr);
    assert!(
        run_out.status.success(),
        "escrow differential binary exited with non-zero status {:?}\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        run_stdout,
        run_stderr
    );
    assert!(
        run_stdout.contains("ESCROW_DIFF_EQUIV_1000_PASS"),
        "expected escrow differential binary stdout to contain 'ESCROW_DIFF_EQUIV_1000_PASS', got:\n{}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&out_dir);
}
