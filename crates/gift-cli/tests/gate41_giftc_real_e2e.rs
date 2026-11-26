// @spec(SPEC-M5)
#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use gift_cli::{cmd_build_legacy as cmd_build, cmd_check_legacy as cmd_check, cmd_doctor, cmd_run_legacy as cmd_run};

fn example_path(file_name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/v1_0_programs")
        .join(file_name)
}

#[test]
fn gate41_check_valid_programs() {
    let valid_programs = [
        "01_ledger_transfer.gift",
        "02_branch_and_checked_math.gift",
        "03_effect_handler_demo.gift",
    ];

    for program in valid_programs {
        let path = example_path(program);
        assert!(
            path.exists(),
            "expected example program to exist at {}",
            path.display()
        );
        let result = cmd_check(&path, false);
        assert!(
            result.is_ok(),
            "expected cmd_check({}, false) to succeed, got Err({:?})",
            program,
            result.err()
        );
    }
}

#[test]
fn gate41_check_rejects_negative_programs() {
    let cases = [
        ("04_reject_at_attr.gift", "E-SYN-NO-AT-ATTR"),
        ("05_reject_pure_io.gift", "E-EFF-PURE-VIOLATION"),
        ("06_reject_type_mismatch.gift", "E-TYP-MISMATCH"),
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
        let err_msg = format!("{err}");
        assert!(
            err_msg.contains(expected_code),
            "expected error for {} to contain '{}', got: {}",
            program,
            expected_code,
            err_msg
        );
    }
}

#[test]
fn gate41_run_on_gift_vm_exact_results() {
    let transfer_path = example_path("01_ledger_transfer.gift");
    let transfer_val = cmd_run(&transfer_path, 10_000)
        .expect("01_ledger_transfer.gift should compile and run cleanly on gift-vm");
    assert_eq!(
        transfer_val, 1000,
        "01_ledger_transfer.gift must evaluate to 1000"
    );

    let branch_path = example_path("02_branch_and_checked_math.gift");
    let branch_val = cmd_run(&branch_path, 10_000)
        .expect("02_branch_and_checked_math.gift should compile and run cleanly on gift-vm");
    assert_eq!(
        branch_val, 260,
        "02_branch_and_checked_math.gift must evaluate to 260"
    );
}

#[test]
fn gate41_build_and_compile_with_rustc() {
    let source_path = example_path("01_ledger_transfer.gift");
    assert!(
        source_path.exists(),
        "expected example program to exist at {}",
        source_path.display()
    );

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate41_build_{}_{}",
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
        "expected cmd_build to succeed, got Err({:?})",
        build_res.err()
    );

    let cargo_toml = out_dir.join("Cargo.toml");
    let lib_rs = out_dir.join("src").join("lib.rs");
    assert!(
        cargo_toml.exists(),
        "expected generated Cargo.toml at {}",
        cargo_toml.display()
    );
    assert!(
        lib_rs.exists(),
        "expected generated src/lib.rs at {}",
        lib_rs.display()
    );

    let rustc_out = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg(&lib_rs)
        .output()
        .expect("failed to invoke rustc on generated src/lib.rs");

    assert!(
        rustc_out.status.success(),
        "rustc failed to compile generated {} (status: {:?})\nstdout:\n{}\nstderr:\n{}",
        lib_rs.display(),
        rustc_out.status.code(),
        String::from_utf8_lossy(&rustc_out.stdout),
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn gate41_doctor_all_crates_healthy() {
    let report = cmd_doctor().expect("cmd_doctor() should succeed with all subsystems healthy");
    assert!(
        !report.trim().is_empty(),
        "cmd_doctor() output must not be empty"
    );

    let normalized = report.to_ascii_lowercase().replace('_', "-");
    let required_subsystems = [
        "author",
        "kernel",
        "ledger",
        "vm",
        "codec",
        "security",
        "numerics",
    ];

    for subsystem in required_subsystems {
        assert!(
            normalized.contains(subsystem),
            "cmd_doctor() report must mention verified subsystem '{}', got:\n{}",
            subsystem,
            report
        );
    }
}
