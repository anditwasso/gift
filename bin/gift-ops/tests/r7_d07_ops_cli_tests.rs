// SPDX-License-Identifier: MPL-2.0
//! Round 7 (D07) CLI integration tests for real file/flag inputs across `gift-ops`.

#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use gift_ir::hash::sha256;
use gift_ops_core::flight_recorder::{FlightRecorderBuilder, FrameKind};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempFile {
    path: PathBuf,
}

impl TempFile {
    fn new(tag: &str, bytes: &[u8]) -> Self {
        let id = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path =
            env::temp_dir().join(format!("gift_ops_r7_{}_{}_{}", std::process::id(), id, tag));
        fs::write(&path, bytes).expect("write temp test file");
        Self { path }
    }

    fn as_str(&self) -> &str {
        self.path.to_str().expect("utf8 temp path")
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn run_ok(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gift-ops"))
        .args(args)
        .output()
        .expect("execute gift-ops binary");
    assert!(
        out.status.success(),
        "gift-ops {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_err(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_gift-ops"))
        .args(args)
        .output()
        .expect("execute gift-ops binary");
    assert!(
        !out.status.success(),
        "gift-ops {:?} unexpectedly succeeded: {}",
        args,
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn to_hex(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[test]
fn replay_verifies_real_gftrec01_file_and_rejects_one_byte_tamper() {
    let mut builder = FlightRecorderBuilder::new();
    builder
        .push(FrameKind::Step, 10, 5_000, b"step:order.open".to_vec())
        .expect("push frame 0");
    builder
        .push(FrameKind::Effect, 11, 4_900, b"effect:ledger.post".to_vec())
        .expect("push frame 1");
    builder
        .push(FrameKind::Checkpoint, 12, 4_850, b"ckpt:settled".to_vec())
        .expect("push frame 2");
    let (stream, tip) = builder.finish().expect("finish stream");

    let valid = TempFile::new("valid.gftrec01", &stream);
    let out = run_ok(&["replay", "--input", valid.as_str()]);
    assert!(out.contains("format=GFTREC01"));
    assert!(out.contains("frames_verified: 3"));
    assert!(out.contains("tamper_rejected: true"));
    assert!(out.contains(&format!("tip_checksum: {}", to_hex(&tip))));

    let mut tampered_bytes = stream.clone();
    let mid = tampered_bytes.len() / 2;
    tampered_bytes[mid] ^= 0x01;
    let tampered = TempFile::new("tampered.gftrec01", &tampered_bytes);
    let err = run_err(&["replay", "--input", tampered.as_str()]);
    assert!(!err.trim().is_empty(), "expected tamper error on stderr");
}

#[test]
fn ddc_verifies_six_lanes_and_rejects_divergence_or_insufficient_lanes() {
    let artifact_a = TempFile::new("ddc_a.bin", b"gift-deterministic-build-v1");
    let artifact_b = TempFile::new("ddc_b.bin", b"gift-divergent-build-v1");
    let expected_hex = to_hex(&sha256(b"gift-deterministic-build-v1"));

    let l1 = format!("CraneliftDev={}", artifact_a.as_str());
    let l2 = format!("LlvmRelease={expected_hex}");
    let l3 = format!("WasmDet={}", artifact_a.as_str());
    let l4 = format!("Rv64Native={expected_hex}");
    let l5 = format!("A64Native={}", artifact_a.as_str());
    let l6 = format!("ReferenceVm={expected_hex}");

    let ok = run_ok(&[
        "ddc", "--lane", &l1, "--lane", &l2, "--lane", &l3, "--lane", &l4, "--lane", &l5, "--lane",
        &l6,
    ]);
    assert!(ok.contains("BIT_EXACT_AGREEMENT"));
    assert!(ok.contains(&format!("digest: {expected_hex}")));

    let l6_bad = format!("ReferenceVm={}", artifact_b.as_str());
    let div_err = run_err(&[
        "ddc", "--lane", &l1, "--lane", &l2, "--lane", &l3, "--lane", &l4, "--lane", &l5, "--lane",
        &l6_bad,
    ]);
    assert!(div_err.contains("divergence"), "got stderr: {div_err}");

    let short_err = run_err(&["ddc", "--lane", &l1, "--lane", &l2]);
    assert!(
        short_err.contains("requires 6 distinct lanes"),
        "got stderr: {short_err}"
    );
}

#[test]
fn pitr_scrubs_real_records_and_tombstones_files() {
    let records = TempFile::new(
        "pitr_records.txt",
        b"alice:tx-1\nbob:tx-2\nbob:profile\ncarol:tx-3\n",
    );
    let tombstones = TempFile::new("pitr_tombstones.txt", b"bob\n");

    let out = run_ok(&[
        "pitr",
        "--records",
        records.as_str(),
        "--tombstones",
        tombstones.as_str(),
    ]);
    assert!(out.contains("tombstone_gate=PASS"));
    assert!(out.contains("surviving_records: 2"));
    assert!(out.contains("purged_records: 2"));

    let out_flag = run_ok(&[
        "pitr",
        "--records",
        records.as_str(),
        "--tombstone",
        "alice",
        "--tombstone",
        "bob",
    ]);
    assert!(out_flag.contains("surviving_records: 1"));
    assert!(out_flag.contains("purged_records: 3"));
}

#[test]
fn calibrate_reads_real_samples_file_and_inline_samples() {
    let samples = TempFile::new("samples.txt", b"# latency ns\n100, 200, 300\n400 500\n");
    let out = run_ok(&[
        "calibrate",
        "--samples",
        samples.as_str(),
        "--name",
        "checkout-step",
    ]);
    assert!(out.contains("gift-ops calibrate: checkout-step"));
    assert!(out.contains("sample_count: 5"));
    assert!(out.contains("min_ns: 100"));
    assert!(out.contains("max_ns: 500"));

    let inline = run_ok(&[
        "calibrate",
        "--sample",
        "10",
        "--sample",
        "20",
        "--sample",
        "30",
    ]);
    assert!(inline.contains("sample_count: 3"));
    assert!(inline.contains("min_ns: 10"));
    assert!(inline.contains("max_ns: 30"));
}

#[test]
fn pkg_resolves_real_manifest_and_enforces_allowed_effects() {
    let manifest = TempFile::new(
        "workspace.manifest",
        b"# name@ver|deps|effects\napp-core@1.0.0|lib-json@1.0.0|port Clock\nlib-json@1.0.0||\n",
    );

    let ok = run_ok(&[
        "pkg",
        "--manifest",
        manifest.as_str(),
        "--root",
        "app-core@1.0.0",
        "--allow-effect",
        "port Clock",
    ]);
    assert!(ok.contains("resolved 2 packages"));
    assert!(ok.contains("app-core@1.0.0"));
    assert!(ok.contains("lib-json@1.0.0"));

    let denied = run_err(&[
        "pkg",
        "--manifest",
        manifest.as_str(),
        "--root",
        "app-core@1.0.0",
    ]);
    assert!(
        denied.contains("unauthorized effect"),
        "expected unauthorized effect error, got: {denied}"
    );
}

#[test]
fn chaos_runs_deterministic_seeded_splitmix64_fault_injection() {
    let r1 = run_ok(&[
        "chaos",
        "--seed",
        "0xCAFEBABE",
        "--steps",
        "24",
        "--scenario",
        "wal-replay-stress",
    ]);
    let r2 = run_ok(&[
        "chaos",
        "--seed",
        "0xCAFEBABE",
        "--steps",
        "24",
        "--scenario",
        "wal-replay-stress",
    ]);
    let r3 = run_ok(&[
        "chaos",
        "--seed",
        "0xDEADBEEF",
        "--steps",
        "24",
        "--scenario",
        "wal-replay-stress",
    ]);
    assert!(r1.contains("all_recovered=true"));
    assert!(r1.contains("total_scenarios: 1"));
    assert_eq!(
        r1, r2,
        "same seed must yield bit-exact deterministic output"
    );
    assert_ne!(r1, r3, "distinct seeds must yield distinct chaos digests");

    let bad_steps = run_err(&["chaos", "--steps", "0"]);
    assert!(bad_steps.contains("--steps must be in 1..=4096"));
}

#[test]
fn unknown_flags_and_missing_values_fail_closed_across_all_six_subcommands() {
    for sub in ["pkg", "ddc", "pitr", "chaos", "calibrate", "replay"] {
        let err = run_err(&[sub, "--definitely-unknown-flag"]);
        assert!(
            err.contains("unknown flag"),
            "subcommand `{sub}` did not reject unknown flag: {err}"
        );
    }
    assert!(run_err(&["replay", "--input"]).contains("missing value for --input"));
    assert!(run_err(&["pkg", "--manifest"]).contains("missing value for --manifest"));
    assert!(run_err(&["ddc", "--lane"]).contains("missing value for --lane"));
    assert!(run_err(&["pitr", "--records"]).contains("missing value for --records"));
    assert!(run_err(&["chaos", "--seed"]).contains("missing value for --seed"));
    assert!(run_err(&["calibrate", "--samples"]).contains("missing value for --samples"));
}
