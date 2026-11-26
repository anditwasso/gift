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
fn gate48_flagship_vault_checks_builds_and_runs_native() {
    let flagship_path = example_path("12_full_v1_flagship_vault.gift");
    assert!(
        flagship_path.exists(),
        "expected flagship example program to exist at {}",
        flagship_path.display()
    );

    // 1. Verify full Gift v1.0 surface flagship program checks cleanly.
    let check_res = cmd_check(&flagship_path, false);
    assert!(
        check_res.is_ok(),
        "expected cmd_check(12_full_v1_flagship_vault.gift, false) to succeed, got Err({:?})",
        check_res.err()
    );

    // 2. Build Rust-0 output into an isolated temp directory.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate48_flagship_{}_{}",
        std::process::id(),
        nanos
    ));
    if out_dir.exists() {
        fs::remove_dir_all(&out_dir).expect("failed to clean stale temp output directory");
    }
    fs::create_dir_all(&out_dir).expect("failed to create temp output directory");

    let build_res = cmd_build(&flagship_path, &out_dir);
    assert!(
        build_res.is_ok(),
        "expected cmd_build(12_full_v1_flagship_vault.gift) to succeed, got Err({:?})",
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

    // 3. Verify all required wired v1.0 surface artifacts in generated src/lib.rs.
    let required_snippets = [
        "#![forbid(unsafe_code)]",
        "pub struct VaultEngineState",
        "pub enum VaultEngineCmd",
        "pub fn identity<T>",
        "pub fn compute_pipeline",
    ];
    for snippet in required_snippets {
        assert!(
            generated_rust.contains(snippet),
            "expected generated src/lib.rs to contain '{}', got:\n{}",
            snippet,
            generated_rust
        );
    }

    // 4. Embed generated code inside `mod gift_gen` (stripping inner `#![forbid(unsafe_code)]`
    //    lines so crate-level attribute lives at the top and generated `pub fn main` never
    //    clashes with the native driver `fn main()`).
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

use gift_gen::{{VaultEngineCmd, VaultEngineState, compute_pipeline, identity, step}};

fn main() {{
    let pipeline_val = compute_pipeline(20);
    let expected = (20 * 2 + 10) + (0 + 1 + 2 + 3 + 4) + 1050;
    assert_eq!(expected, 1110);
    assert_eq!(pipeline_val, 1110);
    assert_eq!(identity(pipeline_val), 1110);

    let initial = VaultEngineState {{ balance: 1000 }};
    let deposited = step(&initial, VaultEngineCmd::Deposit(250));
    assert_eq!(deposited, Ok(VaultEngineState {{ balance: 1250 }}));

    let rejected = step(&initial, VaultEngineCmd::Deposit(0));
    assert!(
        rejected.is_err(),
        "expected guard amt > 0 to reject Deposit(0), got: {{rejected:?}}"
    );

    println!("GATE48_FLAGSHIP_VAULT_NATIVE_PASS");
}}
"#
    );

    let driver_rs_path = out_dir.join("gate48_native_driver.rs");
    let bin_path = out_dir.join("gate48_native_driver_bin");
    fs::write(&driver_rs_path, driver_src)
        .expect("failed to write native driver Rust source");

    // 5. Compile with real `rustc --edition 2024`.
    let rustc_out = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("-o")
        .arg(&bin_path)
        .arg(&driver_rs_path)
        .output()
        .expect("failed to invoke rustc --edition 2024 on gate48 native driver");

    assert!(
        rustc_out.status.success(),
        "rustc --edition 2024 failed to compile {} (status: {:?})\nstdout:\n{}\nstderr:\n{}",
        driver_rs_path.display(),
        rustc_out.status.code(),
        String::from_utf8_lossy(&rustc_out.stdout),
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    // 6. Execute the native binary and assert exit code 0.
    let run_out = Command::new(&bin_path)
        .output()
        .expect("failed to execute compiled gate48 native binary");

    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    let run_stderr = String::from_utf8_lossy(&run_out.stderr);
    assert!(
        run_out.status.success(),
        "gate48 native binary exited with non-zero status {:?}\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        run_stdout,
        run_stderr
    );
    assert!(
        run_stdout.contains("GATE48_FLAGSHIP_VAULT_NATIVE_PASS"),
        "expected gate48 native binary stdout to contain 'GATE48_FLAGSHIP_VAULT_NATIVE_PASS', got:\n{}",
        run_stdout
    );

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn gate48_rejects_duration_days_and_hashmap() {
    let cases = [
        ("13_reject_duration_days.gift", "E-LIT-DURATION-NO-DAYS"),
        ("14_reject_hashmap.gift", "E-COL-NONDETERMINISTIC"),
    ];

    for (program, expected_code) in cases {
        let path = example_path(program);
        assert!(
            path.exists(),
            "expected negative example program to exist at {}",
            path.display()
        );

        let err = cmd_check(&path, false).expect_err(&format!(
            "expected cmd_check({}, false) to fail with {}",
            program, expected_code
        ));
        assert!(
            err.contains(expected_code),
            "expected error for {} to contain '{}', got:\n{}",
            program,
            expected_code,
            err
        );
    }
}
