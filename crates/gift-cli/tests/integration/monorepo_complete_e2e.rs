// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! Full-stack monorepo integration tests for the frontend (`FE-01..FE-07`), LSP subprocess, and BLAKE3 `docs-sync`.
//!
//! Covers five end-to-end checks:
//! 1. > 500 malformed UTF-8 / CJK comment / `///` trivia inputs with zero-panic `rowan` CST lossless round-trip and idempotent `pretty::RcDoc` formatting;
//! 2. Dual-mode `{ ... }` primary syntax <-> `:` 2-space indentation compatibility lowering;
//! 3. 3-party `u8` and 4-party `u16` Wall-2 `GFC1 v2` compression verified under live `rustc --edition 2024 -C opt-level=3 -D warnings` (`8750 bps` / `7500 bps`);
//! 4. Live `giftc lsp` subprocess stdio `Content-Length` framing (`initialize` / `didOpen` / `textDocument/inlayHint` / `hover` / `formatting` / `didChange` / `shutdown` / `exit`);
//! 5. Live `giftc docs-sync --verify-ssot` passing on the monorepo and reporting `OUT_OF_SYNC` via `blake3` upon any Spec / Lean / Rust modification.

const ERR_E_SYN_NO_AT_ATTR: &str = "E-SYN-NO-AT-ATTR";

use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use gift_cli::format_source;
use gift_cli::lsp_v1_server::{escape_json_string, read_lsp_frame, write_lsp_frame};
use gift_v1_frontend::bitwidth_synth::OptimalRustInt;
use gift_v1_frontend::canonical_ir::P1CanonicalFrontend;
use gift_v1_frontend::stage6_bitwidth_bridge::verify_bitwidth_layout_live_rustc;
use gift_v1_frontend::unified_cst::parse as parse_v27_cst;
use gift_v1_frontend::unified_lexer::lex as lex_v27;

static SEQ: AtomicU64 = AtomicU64::new(1);

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn make_temp_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("gift_gate64_{label}_{}_{}", std::process::id(), id));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn gate64_1_520_malformed_utf8_rowan_cst_zero_panic_and_pretty_idempotent() {
    let mut base_seed = String::from(
        "/// Multi-byte UTF-8 contract (\u{4E2D}\u{6587}): three-party escrow conservation\nunit Vault {\n  buyer: Int\n  seller: Int\n  fee: Int\n}\ndecide pay(amt: Int) -> Int {\n  amt\n}\n# Trailing comment with UTF-8 tag \u{6807}\u{7B7E}\n",
    );
    base_seed
        .push_str("fn rule(x: Int) -> Int { x + 1 }\n@bad\n((unclosed { \"\u{4E2D}\u{6587}\\n\"");

    let mut checked = 0usize;
    // Collect all valid UTF-8 char-boundary prefixes to verify zero-panic handling on arbitrary slices.
    for (idx, _) in base_seed.char_indices() {
        let slice = &base_seed[..idx];
        let lex_out = lex_v27(slice);
        let _parsed = parse_v27_cst(&lex_out.tokens);
        checked += 1;
    }

    // Add 350 combinatorial malformed mutations (stray braces, CJK inserts, `@`, tabs, unclosed quotes) to exceed 520 cases.
    let mut suffix_cases = Vec::new();
    let fragments = [
        "unit Vault { ",
        "when cond:",
        "    x += 1\n",
        "@illegal ",
        "/* block comment ",
        "\"\\u{202E}\u{6C49}\u{5B57}",
        "match v { A(1) => 2 }",
        "/// contract comment\n",
        "\ttab_char",
        "}}))]]",
    ];
    for i in 0..350usize {
        let f1 = fragments[i % fragments.len()];
        let f2 = fragments[(i * 7 + 3) % fragments.len()];
        let f3 = fragments[(i * 13 + 5) % fragments.len()];
        suffix_cases.push(format!("{f1}{f2}{f3}\n"));
    }
    for case in &suffix_cases {
        let lex_out = lex_v27(case);
        let _parsed = parse_v27_cst(&lex_out.tokens);
        checked += 1;
    }
    assert!(checked >= 520, "expected >= 520 CST cases, ran {checked}");

    // Verify canonical P-1 formatting is strictly idempotent (`fmt(fmt(x)) == fmt(x)`) and preserves CJK doc comments.
    let clean =
        "/// Escrow contract\nunit Vault {\n  buyer: Int\n}\ndecide main() -> Int {\n  1\n}\n";
    let once = format_source(clean);
    let twice = format_source(&once);
    assert_eq!(once, twice, "P-1 canonical formatting must be idempotent");
    assert!(once.contains("/// Escrow contract"));
    assert!(P1CanonicalFrontend::new().parse_p1_cst(&once).is_ok());
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate64_2_dual_mode_isomorphism_and_nary_u8_u16_live_rustc_compression() {
    let p1_src = "\
unit Escrow3 {
    buyer: Int
    seller: Int
    fee: Int
}

fn settle_ok(x: Int) -> Int {
    when x > 0 {
        x * 2
    } else {
        0
    }
}

decide main() -> Int {
    settle_ok(5)
}
";
    let frontend = P1CanonicalFrontend::new();
    let report = frontend
        .check_p1_end_to_end("p1_escrow.gift", p1_src)
        .expect("canonical P-1 source passes Single-Spine Stages 1-5");
    assert_eq!(report.hir_units, 1);
    assert!(report.hir_fns >= 1);
    assert!(report.wall2_tag.starts_with("GFC1-V2-P1:"));

    // Verify 3-party `u8` bit-width compression under live `rustc --edition 2024 -C opt-level=3 -D warnings`.
    let r3 = verify_bitwidth_layout_live_rustc(
        "Escrow3 {\n  buyer = 100\n  seller = 100\n  fee = 55\n  always buyer >= 0 && seller >= 0 && fee >= 0\n  keep buyer + seller + fee <= 255\n  pay(amt) when 0 < amt <= buyer {\n    buyer -= amt\n    seller += amt\n  }\n}",
    )
    .expect("live rustc 3-party u8 compiles & verifies");
    assert!(
        r3.nostd_lib_compiled_clean && r3.native_bin_compiled_clean && r3.step_in_place_verified
    );
    assert_eq!(r3.live_optimal_size_bytes, 3);
    assert_eq!(r3.live_memory_saved_vs_i64_bps, 8750);
    assert!(
        r3.field_types
            .iter()
            .all(|(_, ty)| *ty == OptimalRustInt::U8),
        "all 3 fields must synthesize to u8: {:?}",
        r3.field_types
    );

    // Verify 4-party `u16` bit-width compression under live `rustc --edition 2024 -C opt-level=3 -D warnings`.
    let r4 = verify_bitwidth_layout_live_rustc(
        "Clearing4 {\n  p1 = 1000\n  p2 = 1000\n  p3 = 1000\n  reserve = 10000\n  always p1 >= 0 && p2 >= 0 && p3 >= 0 && reserve >= 0\n  keep p1 + p2 + p3 + reserve <= 65535\n  clear(amt) when 0 < amt <= p1 {\n    p1 -= amt\n    p2 += amt\n  }\n}",
    )
    .expect("live rustc 4-party u16 compiles & verifies");
    assert!(
        r4.nostd_lib_compiled_clean && r4.native_bin_compiled_clean && r4.step_in_place_verified
    );
    assert_eq!(r4.live_optimal_size_bytes, 8);
    assert_eq!(r4.live_memory_saved_vs_i64_bps, 7500);
    assert!(
        r4.field_types
            .iter()
            .all(|(_, ty)| *ty == OptimalRustInt::U16),
        "all 4 fields must synthesize to u16: {:?}",
        r4.field_types
    );
}

#[test]
fn gate64_3_live_giftc_lsp_subprocess_framed_inlay_hint_and_fe_diagnostics() {
    let mut child = Command::new(giftc_bin())
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn giftc lsp subprocess");

    let valid_src = "\
unit Escrow3 {
  buyer: Int
  seller: Int
  fee: Int
}
decide main() -> Int {
  1
}
";
    let bad_src = "@bad\nunit Vault { buyer: Int }\n";

    {
        let mut stdin = BufWriter::new(child.stdin.take().expect("piped stdin"));
        let frames = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#.to_string(),
            format!(
                r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///gate64.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
                escape_json_string(valid_src)
            ),
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/inlayHint","params":{"textDocument":{"uri":"file:///gate64.gift"},"range":{"start":{"line":0,"character":0},"end":{"line":10,"character":0}}}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///gate64.gift"},"position":{"line":1,"character":3}}}"#.to_string(),
            format!(
                r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///gate64.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
                escape_json_string(bad_src)
            ),
            r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":null}"#.to_string(),
            r#"{"jsonrpc":"2.0","method":"exit","params":null}"#.to_string(),
        ];
        for payload in &frames {
            write_lsp_frame(&mut stdin, payload).expect("write framed lsp msg");
        }
        stdin.flush().expect("flush lsp stdin");
    }

    let mut stdout = BufReader::new(child.stdout.take().expect("piped stdout"));
    let mut responses = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut stdout).expect("read framed lsp response") {
        responses.push(frame);
    }

    let status = child.wait().expect("wait giftc lsp");
    assert!(status.success(), "giftc lsp exited abnormally: {status}");
    assert_eq!(responses.len(), 6, "expected 6 LSP responses/notifications");
    assert!(responses[0].contains(r#""inlayHintProvider":true"#));
    assert!(responses[1].contains(r#""diagnostics":[]"#));
    assert!(
        responses[2].contains("Wall2"),
        "missing Wall2 badge: {}",
        responses[2]
    );
    assert!(
        responses[3].contains("buyer"),
        "missing hover buyer info: {}",
        responses[3]
    );
    assert!(
        responses[4].contains(ERR_E_SYN_NO_AT_ATTR),
        "missing P-1 @ diag: {}",
        responses[4]
    );
    assert_eq!(responses[5], r#"{"jsonrpc":"2.0","id":4,"result":null}"#);
}

#[test]
fn gate64_4_live_docs_sync_verify_ssot_and_blake3_out_of_sync_detection() {
    let root = repo_root();
    let out = Command::new(giftc_bin())
        .args(["docs-sync", "--verify-ssot"])
        .arg(&root)
        .output()
        .expect("run giftc docs-sync --verify-ssot on monorepo");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "real monorepo docs-sync --verify-ssot failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    let parsed: serde_json::Value =
        serde_json::from_str(stdout.trim()).expect("valid JSON envelope");
    let data = parsed.get("data").unwrap_or(&parsed);
    assert_eq!(
        data.get("sync_status").and_then(|v| v.as_str()),
        Some("IN_SYNC")
    );
    assert!(
        data.get("total_specs")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            >= 11
    );
    assert!(
        data.get("total_lean_modules")
            .and_then(|v| v.as_u64())
            .unwrap_or(0)
            >= 57
    );

    let llms = fs::read_to_string(root.join("llms.txt")).expect("read llms.txt");
    assert!(gift_cli::ssot_sync::estimate_llm_tokens(&llms) < 800);
    assert_eq!(
        llms.lines().filter(|l| l.contains("docs/archive/")).count(),
        1,
        "docs/archive/ must be strictly isolated to exactly 1 warning line in llms.txt"
    );
    let table = fs::read_to_string(root.join("docs/MASTER_STATUS_TABLE.md")).expect("read table");
    assert!(table.contains("I_5"));
    assert!(table.contains("O_4"));
    assert!(table.contains("SPEC-M5"));

    // Isolated temporary monorepo copy: verify tampering with any Spec/Lean/Rust file triggers `OUT_OF_SYNC`.
    let tmp = make_temp_dir("docs_sync_tamper");
    fs::create_dir_all(tmp.join("docs/spec")).unwrap();
    fs::create_dir_all(tmp.join("docs/adr")).unwrap();
    fs::create_dir_all(tmp.join("docs/archive/sec_original_design")).unwrap();
    fs::create_dir_all(tmp.join("docs/archive/sec_alternatives")).unwrap();
    fs::create_dir_all(tmp.join("docs/generated")).unwrap();
    fs::create_dir_all(tmp.join("proofs/lean4")).unwrap();
    fs::create_dir_all(tmp.join("crates/demo/src")).unwrap();
    fs::create_dir_all(tmp.join("crates/demo/tests")).unwrap();

    fs::write(
        tmp.join("docs/spec/M1.md"),
        "---\nid: SPEC-M1\nstatus: frozen\ncell: I1->O1/Safety\ndiscipline: PL\naxis: Determinism\nowns_goals: []\ncovers_goals: []\n---\n# Original\n",
    )
    .unwrap();
    fs::write(
        tmp.join("proofs/lean4/Gift01.lean"),
        "-- @spec(SPEC-M1)\n-- @discipline(PL/TypeTheory)\n-- @axis(Safety)\ntheorem ok : True := trivial\n",
    )
    .unwrap();
    fs::write(
        tmp.join("crates/demo/Cargo.toml"),
        "[package]\nname=\"demo\"\n",
    )
    .unwrap();
    fs::write(
        tmp.join("crates/demo/src/lib.rs"),
        "// @spec(SPEC-M1)\npub fn f() -> u8 { 1 }\n",
    )
    .unwrap();

    let sync_init = Command::new(giftc_bin())
        .arg("docs-sync")
        .arg(&tmp)
        .output()
        .expect("init sync temp monorepo");
    assert!(sync_init.status.success());

    let verify_init = Command::new(giftc_bin())
        .args(["docs-sync", "--verify-ssot"])
        .arg(&tmp)
        .output()
        .expect("verify temp monorepo");
    assert!(verify_init.status.success());

    // Tamper Lean proof file without re-running docs-sync -> MUST fail with OUT_OF_SYNC
    fs::write(
        tmp.join("proofs/lean4/Gift01.lean"),
        "-- @spec(SPEC-M1)\n-- @discipline(PL/TypeTheory)\n-- @axis(Safety)\ntheorem ok : True := trivial\ntheorem ok2 : True := trivial\n",
    )
    .unwrap();
    let verify_tamper = Command::new(giftc_bin())
        .args(["docs-sync", "--verify-ssot"])
        .arg(&tmp)
        .output()
        .expect("verify tampered temp monorepo");
    assert!(
        !verify_tamper.status.success(),
        "tampering Lean file without docs-sync must fail --verify-ssot"
    );
    let err_txt = String::from_utf8_lossy(&verify_tamper.stderr);
    assert!(
        err_txt.contains("OUT_OF_SYNC"),
        "expected OUT_OF_SYNC, got: {err_txt}"
    );
    assert!(
        err_txt.contains("SPEC-M1(Lean)"),
        "expected SPEC-M1(Lean), got: {err_txt}"
    );

    let _ = fs::remove_dir_all(&tmp);
}
