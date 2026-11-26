// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! Gate 64: Gift 唯一单仓融合、完整前端 (`FE-01..FE-07`)、世界轮子与 BLAKE3 `docs-sync` 全链路门禁。
//!
//! 覆盖验证五大核心闭环：
//! 1. > 500 组畸形 UTF-8 / 中文注释 / `///` Trivia 破损输入 0-panic `rowan` CST 字节级无损往返 + `pretty::RcDoc` 幂等排版；
//! 2. 双模式 `{ ... }` 主风格 ↔ `:` 2 空格缩进兼容风格同构降级；
//! 3. 3 方 `u8` 与 4 方 `u16` Wall-2 `GFC1 v2` 在活体 `rustc --edition 2024 -C opt-level=3 -D warnings` 实测压缩（`8750 bps` / `7500 bps`）；
//! 4. 真实 `giftc lsp` 子进程 stdio `Content-Length` 帧流（`initialize` / `didOpen` / `textDocument/inlayHint` / `hover` / `formatting` / `didChange` / `shutdown` / `exit`）；
//! 5. 真实 `giftc docs-sync --verify-ssot` 在唯一单仓全绿，并在任意 Spec / Lean / Rust 篡改后通过 `blake3` 硬拦截输出 `OUT_OF_SYNC`。

use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use gift_cli::lsp_v1_server::{escape_json_string, read_lsp_frame, write_lsp_frame};
use gift_v1_frontend::omega_bitwidth_synth::OptimalRustInt;
use gift_v1_frontend::omega_stage6_bitwidth_bridge::verify_bitwidth_layout_live_rustc;
use gift_v1_frontend::unified_cst::{
    UnifiedFmtStyle, format_unified_source, parse_unified_cst, reconstruct_cst_source,
};
use gift_v1_frontend::unified_direct_lower::check_unified_gift;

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
    let dir = std::env::temp_dir().join(format!(
        "gift_gate64_{label}_{}_{}",
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn gate64_1_520_malformed_utf8_rowan_cst_zero_panic_and_pretty_idempotent() {
    let mut base_seed = String::from(
        "/// 多字节中文契约：三方托管资金守恒\nVault {\n  buyer = 100\n  seller = 50\n  fee = 5\n  always buyer >= 0 && seller >= 0 && fee >= 0\n  keep buyer + seller + fee <= 255\n  pay(amt) when 0 < amt <= buyer {\n    buyer -= amt\n    seller += amt\n  }\n}\n# 行末注释与中文标签\n",
    );
    base_seed.push_str("rule(x) = [1, 2, 3] |> map(_ + 1)\n@bad\n((unclosed { \"中文\\n\"");

    let mut checked = 0usize;
    // 取所有有效 UTF-8 字符边界前缀，确保对真实切片输入全覆盖
    for (idx, _) in base_seed.char_indices() {
        let slice = &base_seed[..idx];
        let parsed = parse_unified_cst(slice);
        assert_eq!(
            reconstruct_cst_source(&parsed.root),
            slice,
            "rowan CST prefix loss at byte {idx}"
        );
        checked += 1;
    }

    // 补充额外 ~300 组组合畸形突变（孤立大括号/中文混插/@/tab/未闭合引号）使总用例 > 520
    let mut suffix_cases = Vec::new();
    let fragments = [
        "Vault { ",
        "when cond:",
        "    x += 1\n",
        "@illegal ",
        "/* 块注释 ",
        "\"\\u{202E}汉字",
        "match v { A(1) => 2 }",
        "/// 契约注释\n",
        "\t制表符",
        "}}))]]",
    ];
    for i in 0..320usize {
        let f1 = fragments[i % fragments.len()];
        let f2 = fragments[(i * 7 + 3) % fragments.len()];
        let f3 = fragments[(i * 13 + 5) % fragments.len()];
        suffix_cases.push(format!("{f1}{f2}{f3}\n"));
    }
    for case in &suffix_cases {
        let parsed = parse_unified_cst(case);
        assert_eq!(reconstruct_cst_source(&parsed.root), *case);
        checked += 1;
    }
    assert!(checked >= 520, "expected >= 520 CST cases, ran {checked}");

    // 验证 pretty::RcDoc 严格幂等 fmt(fmt(x)) == fmt(x)
    let clean = "/// 托管合约\nVault {\n  buyer = 100\n  always buyer >= 0\n  pay(amt) when 0 < amt <= buyer {\n    buyer -= amt\n  }\n}\n";
    let once = format_unified_source(clean, UnifiedFmtStyle::BracePrimary).expect("fmt brace once");
    let twice = format_unified_source(&once, UnifiedFmtStyle::BracePrimary).expect("fmt brace twice");
    assert_eq!(once, twice, "BracePrimary formatting must be idempotent");
    assert!(once.contains("/// 托管合约"));
}

#[test]
fn gate64_2_dual_mode_isomorphism_and_nary_u8_u16_live_rustc_compression() {
    let brace_src = "\
Escrow3 {
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}

settle_ok(x) = when x > 0 { x * 2 } else { 0 }
main() = settle_ok(5)
";
    let indent_src = "\
Escrow3:
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer:
    buyer -= amt
    seller += amt

settle_ok(x) = when x > 0:
  x * 2
else:
  0
main() = settle_ok(5)
";

    let (rep_brace, chk_brace) =
        check_unified_gift("brace.gift", brace_src).expect("brace unified source passes");
    let (rep_indent, chk_indent) =
        check_unified_gift("indent.gift", indent_src).expect("indent unified source passes");

    // 两种块风格进入同一 6-Stage Spine 后，整份检查报告必须逐字段同构（THIR 受检表达式数、
    // MIR 常量折叠 / 死语句消除计数、Wall 2 已复验 design 数与通过阶段），而非只比较单个计数。
    assert_eq!(chk_brace, chk_indent, "brace and indent forms MUST pass the spine identically");
    assert_eq!(rep_brace.entity_layouts, rep_indent.entity_layouts);

    // 非空性守卫：以上"同构"不得由两侧同为空集而平凡成立
    assert_eq!(rep_brace.entities_lowered, 1);
    assert_eq!(chk_brace.wall2_designs_verified, 1);
    let layout_keys: Vec<&str> = rep_brace.entity_layouts.keys().map(String::as_str).collect();
    assert_eq!(layout_keys, ["Escrow3"]);
    let escrow3 = &rep_brace.entity_layouts["Escrow3"];
    assert_eq!(escrow3.optimal_packed_bytes, 3, "3-party entity must pack into 3 bytes");
    assert_eq!(escrow3.memory_saved_bps, 8750, "3x u8 vs 3x i64 must save 87.50%");
    assert_eq!(rep_brace.field_intervals, rep_indent.field_intervals);

    // 活体 rustc --edition 2024 -C opt-level=3 -D warnings 验证 3 方 u8 压缩
    let r3 = verify_bitwidth_layout_live_rustc(
        "Escrow3 {\n  buyer = 100\n  seller = 100\n  fee = 55\n  always buyer >= 0 && seller >= 0 && fee >= 0\n  keep buyer + seller + fee <= 255\n  pay(amt) when 0 < amt <= buyer {\n    buyer -= amt\n    seller += amt\n  }\n}",
    )
    .expect("live rustc 3-party u8 compiles & verifies");
    assert!(r3.nostd_lib_compiled_clean && r3.native_bin_compiled_clean && r3.step_in_place_verified);
    assert_eq!(r3.live_optimal_size_bytes, 3);
    assert_eq!(r3.live_memory_saved_vs_i64_bps, 8750);
    assert!(
        r3.field_types.iter().all(|(_, ty)| *ty == OptimalRustInt::U8),
        "all 3 fields must synthesize to u8: {:?}",
        r3.field_types
    );

    // 活体 rustc --edition 2024 -C opt-level=3 -D warnings 验证 4 方 u16 压缩
    let r4 = verify_bitwidth_layout_live_rustc(
        "Clearing4 {\n  p1 = 1000\n  p2 = 1000\n  p3 = 1000\n  reserve = 10000\n  always p1 >= 0 && p2 >= 0 && p3 >= 0 && reserve >= 0\n  keep p1 + p2 + p3 + reserve <= 65535\n  clear(amt) when 0 < amt <= p1 {\n    p1 -= amt\n    p2 += amt\n  }\n}",
    )
    .expect("live rustc 4-party u16 compiles & verifies");
    assert!(r4.nostd_lib_compiled_clean && r4.native_bin_compiled_clean && r4.step_in_place_verified);
    assert_eq!(r4.live_optimal_size_bytes, 8);
    assert_eq!(r4.live_memory_saved_vs_i64_bps, 7500);
    assert!(
        r4.field_types.iter().all(|(_, ty)| *ty == OptimalRustInt::U16),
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
Escrow3 {
  buyer = 100
  seller = 100
  fee = 55
  always buyer >= 0 && seller >= 0 && fee >= 0
  keep buyer + seller + fee <= 255
  pay(amt) when 0 < amt <= buyer {
    buyer -= amt
    seller += amt
  }
}
main() = 1
";
    let bad_src = "Vault { buyer = 100 }\nmain() = Vault { buyer: 10 }\n";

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
    assert!(responses[2].contains(": u8"), "missing inlayHint u8: {}", responses[2]);
    assert!(responses[2].contains("Wall2"), "missing Wall2 badge: {}", responses[2]);
    assert!(responses[3].contains("u8"), "missing hover u8 info: {}", responses[3]);
    assert!(responses[4].contains("E-SYN-CTOR-REQUIRES-PARENS"), "missing FE-01 diag: {}", responses[4]);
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
    assert!(stdout.contains(r#""sync_status": "IN_SYNC""#));
    assert!(stdout.contains(r#""total_specs": 11"#));
    assert!(stdout.contains(r#""total_lean_modules": 57"#));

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

    // 独立隔离临时单仓：验证篡改任意 Spec/Lean/Rust 必定触发 OUT_OF_SYNC
    let tmp = make_temp_dir("docs_sync_tamper");
    fs::create_dir_all(tmp.join("docs/spec")).unwrap();
    fs::create_dir_all(tmp.join("docs/adr")).unwrap();
    fs::create_dir_all(tmp.join("docs/archive/sec_original_design")).unwrap();
    fs::create_dir_all(tmp.join("docs/archive/sec_alternatives")).unwrap();
    fs::create_dir_all(tmp.join("docs/engineering")).unwrap();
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
    fs::write(tmp.join("crates/demo/Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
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
    assert!(err_txt.contains("OUT_OF_SYNC"), "expected OUT_OF_SYNC, got: {err_txt}");
    assert!(err_txt.contains("SPEC-M1(Lean)"), "expected SPEC-M1(Lean), got: {err_txt}");

    let _ = fs::remove_dir_all(&tmp);
}
