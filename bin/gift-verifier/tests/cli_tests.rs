// SPDX-License-Identifier: MPL-2.0
use std::process::{Command, Output};
use std::{env, fs};

use gift_tcb_core::gfc3::{
    GFC3_VERSION, Gfc3Header, OP_RUP_ADD, TERM_VAR, compute_cert_sha256, compute_vc_sha256,
    step_tag,
};
use gift_tcb_core::sha256::Sha256;

fn run_verifier(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gift-verifier"))
        .args(args)
        .output()
        .expect("execute gift-verifier binary")
}

fn build_selftest_gfc3(artifact: &[u8; 32]) -> Vec<u8> {
    let (s1, s2, s3): (&[u8], &[u8], &[u8]) = (
        &[0x03, TERM_VAR, 0, 0x01],
        &[0x05, 0, 0x03, 0x01, 0, 0x03, 0x03],
        &[step_tag(OP_RUP_ADD, 0), 0x01, 0x05, 0x03, 0x05],
    );
    let vc = compute_vc_sha256(s1, s2);
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: (s1.len() + s2.len() + s3.len()) as u32,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 = compute_cert_sha256(artifact, &hdr.prefix_bytes(), &vc, s3);
    [&hdr.to_bytes(), s1, s2, s3].concat()
}

#[test]
fn cli_flags_and_selftest_pass() {
    let help = run_verifier(&[]);
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("gift-verifier"));

    let version = run_verifier(&["--version"]);
    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("gift-verifier"));

    let gates = run_verifier(&["--gates"]);
    assert!(gates.status.success());
    assert!(String::from_utf8_lossy(&gates.stdout).contains("gift-mk-crypto-ct"));

    let selftest = run_verifier(&["--self-test"]);
    assert!(selftest.status.success());
    let selftest_out = String::from_utf8_lossy(&selftest.stdout);
    assert!(selftest_out.contains("PASS") && selftest_out.contains("mk_mask=0x1fff"));

    assert!(!run_verifier(&["--verify-gfc3", "p.gfc3"]).status.success());
    assert!(
        !run_verifier(&[
            "--verify-gfc3",
            "p.gfc3",
            "--artifact",
            "a.gift",
            "--artifact-sha256",
            &"00".repeat(32),
        ])
        .status
        .success()
    );
    assert!(!run_verifier(&["--bogus"]).status.success());
}

#[test]
fn verify_gfc3_with_artifact_file_pass() {
    let (dir, pid) = (env::temp_dir(), std::process::id());
    let (art_path, gfc_path) = (
        dir.join(format!("gift_verifier_cli_test_{pid}.gift")),
        dir.join(format!("gift_verifier_cli_test_{pid}.gfc3")),
    );
    let art_bytes = b"fn main() -> Int { 0 }\n";
    fs::write(&art_path, art_bytes).expect("write artifact");
    fs::write(&gfc_path, build_selftest_gfc3(&Sha256::digest(art_bytes))).expect("write gfc3");

    let out = run_verifier(&[
        "--verify-gfc3",
        gfc_path.to_str().unwrap(),
        "--artifact",
        art_path.to_str().unwrap(),
    ]);
    let _ = (fs::remove_file(&art_path), fs::remove_file(&gfc_path));
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("gfc3: ACCEPTED"));
}

#[test]
fn verify_zone_a_flag_passes_clean_and_rejects_unsafe() {
    assert!(!run_verifier(&["--verify-zone-a"]).status.success());
    let (dir, pid) = (env::temp_dir(), std::process::id());
    let (ok_path, bad_path) = (
        dir.join(format!("gift_verifier_cli_za_ok_{pid}.rs")),
        dir.join(format!("gift_verifier_cli_za_bad_{pid}.rs")),
    );
    fs::write(
        &ok_path,
        b"#![no_std]\n#![forbid(unsafe_code)]\npub fn f(x: i64) -> i64 { x }\n",
    )
    .expect("write clean zone-a");
    fs::write(
        &bad_path,
        b"#![no_std]\n#![forbid(unsafe_code)]\npub fn f() { unsafe {} }\n",
    )
    .expect("write unsafe zone-a");

    let ok_out = run_verifier(&["--verify-zone-a", &ok_path.to_string_lossy()]);
    let bad_out = run_verifier(&["--verify-zone-a", &bad_path.to_string_lossy()]);
    let _ = (fs::remove_file(&ok_path), fs::remove_file(&bad_path));

    assert!(ok_out.status.success());
    assert!(String::from_utf8_lossy(&ok_out.stdout).starts_with("zone-a: PASS"));
    assert!(!bad_out.status.success());
    assert!(String::from_utf8_lossy(&bad_out.stderr).contains("zone-a: FAIL"));
}
