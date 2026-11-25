//! Gate 23: Gift v1.0 Real Runnable Rust Cargo Crate Emitter Verification.
//!
//! Verifies that `crate_emitter` produces a complete, self-contained Rust 2024
//! Cargo crate on disk, enforces `#![forbid(unsafe_code)]`, strips duplicate
//! standalone crate headers, rejects path-traversal crate names, and emits
//! genuinely compilable Rust (`rustc --edition 2024 --crate-type lib`).

use std::fs;
use std::process::Command;

use gift_author_kernel::crate_emitter::{
    EmitCrateConfig, compile_gift_to_crate, emit_runnable_rust_crate,
};

const SAMPLE_GENERATED_LIB_RS: &str = r#"#![crate_name = "payment_check"]
#![crate_type = "lib"]
#![forbid(unsafe_code)]

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaymentOrder {
    pub amount_cents: i64,
    pub approved: bool,
}

pub fn validate_order(order: &PaymentOrder) -> bool {
    order.approved && order.amount_cents > 0 && order.amount_cents <= 100_000
}
"#;

const SAMPLE_GIFT_SOURCE: &str = r#"
record PaymentOrder {
  amount_cents: Int;
  approved: Bool;
}

export design PaymentCheck(order: PaymentOrder) {
  must PositiveAmount: order.amount_cents > 0;
  must MaxCap: order.amount_cents <= 100000;
}
"#;

#[test]
fn gate23_emit_runnable_rust_crate_and_compile_with_rustc() {
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate23_emit_crate_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&out_dir);

    let cfg = EmitCrateConfig {
        crate_name: "payment_check".to_owned(),
        out_dir: out_dir.clone(),
        emit_main: true,
    };

    let report = emit_runnable_rust_crate(SAMPLE_GENERATED_LIB_RS, &cfg)
        .expect("emit_runnable_rust_crate should succeed");

    assert_eq!(report.out_dir, out_dir);
    assert!(report.verified_zero_unsafe);
    assert_eq!(
        report.files_written,
        vec![
            "Cargo.toml".to_owned(),
            "src/lib.rs".to_owned(),
            "src/main.rs".to_owned(),
        ]
    );

    let cargo_toml_path = out_dir.join("Cargo.toml");
    let lib_rs_path = out_dir.join("src/lib.rs");
    let main_rs_path = out_dir.join("src/main.rs");

    assert!(cargo_toml_path.is_file(), "Cargo.toml must exist on disk");
    assert!(lib_rs_path.is_file(), "src/lib.rs must exist on disk");
    assert!(main_rs_path.is_file(), "src/main.rs must exist on disk");

    let cargo_toml = fs::read_to_string(&cargo_toml_path).expect("read Cargo.toml");
    assert!(cargo_toml.contains("name = \"payment_check\""));
    assert!(cargo_toml.contains("edition = \"2024\""));

    let lib_rs = fs::read_to_string(&lib_rs_path).expect("read src/lib.rs");
    assert!(lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert_eq!(
        lib_rs.matches("#![forbid(unsafe_code)]").count(),
        1,
        "duplicate #![forbid(unsafe_code)] headers must be stripped"
    );
    assert!(
        !lib_rs.contains("#![crate_name"),
        "duplicate #![crate_name] header must be stripped"
    );
    assert!(
        !lib_rs.contains("#![crate_type"),
        "duplicate #![crate_type] header must be stripped"
    );
    assert!(lib_rs.contains("pub const fn checked_add_i64"));
    assert!(lib_rs.contains("pub const fn checked_sub_i64"));
    assert!(lib_rs.contains("pub const fn checked_mul_i64"));

    let main_rs = fs::read_to_string(&main_rs_path).expect("read src/main.rs");
    assert!(main_rs.contains("use payment_check as gift_crate;"));

    // Prove the emitted src/lib.rs is genuinely compilable Rust 2024 code
    let rlib_out = out_dir.join("libpayment_check.rlib");
    let output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg("payment_check")
        .arg(&lib_rs_path)
        .arg("-o")
        .arg(&rlib_out)
        .output()
        .expect("rustc must be available to compile emitted crate");

    assert!(
        output.status.success(),
        "rustc failed to compile emitted src/lib.rs:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(rlib_out.is_file(), "compiled .rlib artifact must exist");

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn gate23_compile_gift_to_crate_end_to_end() {
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate23_e2e_crate_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&out_dir);

    let cfg = EmitCrateConfig {
        crate_name: "gift_payment_e2e".to_owned(),
        out_dir: out_dir.clone(),
        emit_main: true,
    };

    let report = compile_gift_to_crate(SAMPLE_GIFT_SOURCE, &cfg)
        .expect("compile_gift_to_crate should compile Gift source and emit crate");

    assert!(report.verified_zero_unsafe);
    assert!(out_dir.join("Cargo.toml").is_file());
    assert!(out_dir.join("src/lib.rs").is_file());
    assert!(out_dir.join("src/main.rs").is_file());

    let lib_rs_path = out_dir.join("src/lib.rs");
    let rlib_out = out_dir.join("libgift_payment_e2e.rlib");
    let output = Command::new("rustc")
        .arg("--edition")
        .arg("2024")
        .arg("--crate-type")
        .arg("lib")
        .arg("--crate-name")
        .arg("gift_payment_e2e")
        .arg(&lib_rs_path)
        .arg("-o")
        .arg(&rlib_out)
        .output()
        .expect("rustc must be available to compile emitted Gift crate");

    assert!(
        output.status.success(),
        "rustc failed to compile Gift-emitted src/lib.rs:\nstderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let _ = fs::remove_dir_all(&out_dir);
}

#[test]
fn gate23_rejects_path_traversal_and_unsafe_code() {
    let out_dir = std::env::temp_dir().join(format!(
        "gift_gate23_reject_{}",
        std::process::id()
    ));

    for bad_name in ["../evil", "foo/bar", "foo\\bar", "", "123invalid", "unsafe"] {
        let cfg = EmitCrateConfig {
            crate_name: bad_name.to_owned(),
            out_dir: out_dir.clone(),
            emit_main: false,
        };
        let err = emit_runnable_rust_crate("pub fn ok() -> i64 { 1 }", &cfg)
            .expect_err("malicious or invalid crate_name must be rejected");
        assert!(
            !err.is_empty(),
            "error message for invalid crate_name '{bad_name}' must be non-empty"
        );
    }

    let safe_cfg = EmitCrateConfig {
        crate_name: "safe_crate".to_owned(),
        out_dir: out_dir.clone(),
        emit_main: false,
    };
    let unsafe_err = emit_runnable_rust_crate("pub fn bad() { unsafe { } }", &safe_cfg)
        .expect_err("unsafe keyword in generated Rust must be rejected");
    assert!(unsafe_err.contains("unsafe"));
}
