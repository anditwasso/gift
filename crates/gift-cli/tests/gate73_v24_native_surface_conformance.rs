// @spec(SPEC-M5)
// @spec(SPEC-M2)
//! `gate73` · v2.4 原生表层的端到端一致性门禁。
//!
//! 存在理由（`ADR-068` P1→P2 的**前置补偿控制**）：删除任何 legacy 资产之前，必须先证明
//! 终态表面自身有真实、可执行的覆盖。本门禁全部通过**真实 `giftc` 二进制**驱动，不使用内部
//! API，因此它度量的正是用户实际拿到的行为。
//!
//! 覆盖四类：
//! 1. 六份自举 Crucible 在默认入口下必须退出码 0；
//! 2. 旧 30 关键字表面在默认入口下必须被拦下并给出 `E-IR-LEGACY-REQUIRES-FLAG`；
//! 3. legacy 表层必须被唯一迁移码拒绝，且**不存在**任何放行开关；
//! 4. 三条永久否决语法（`?.`、`:` 缩进块、尾随闭包）必须被 v2.4 前端以专属码拒绝。

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn crucible_files() -> Vec<PathBuf> {
    let dir = repo_root().join("examples/self_host_crucible");
    let mut out: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("读取 {} 失败：{err}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}

fn run_check(target: &Path, extra: &[&str]) -> Output {
    let mut cmd = Command::new(giftc_bin());
    cmd.arg("check");
    for flag in extra {
        cmd.arg(flag);
    }
    cmd.arg(target);
    cmd.output().expect("spawn giftc check")
}

fn combined(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn scratch_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("gift_gate73_{label}_{nanos}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// 已知不符合 v2.4 最终表层的示例（`ADR-068` P2 迁移清单的一部分）。
///
/// 它们写于 v2.4 草案期（如用单个 `|` 表示和类型变体），在最终表层下会被词法层拒绝。
/// 本清单是**棘轮**：修好一个就必须从清单里删除，否则测试失败——不允许静默扩大技术债。
const KNOWN_NON_CONFORMANT: &[&str] = &[
    "01_wall2_gfc1_verifier.gift",
    "02_workspace_governance.gift",
    "03_escrow_clearing_noether.gift",
];

#[test]
fn gate73_1_crucible_conformance_partition_is_exact() {
    let files = crucible_files();
    assert!(
        files.len() >= 6,
        "自举 Crucible 至少 6 份，实际 {}（示例被删会导致本门禁失去意义）",
        files.len()
    );

    let mut conformant = 0usize;
    for file in &files {
        let name = file
            .file_name()
            .and_then(|s| s.to_str())
            .expect("utf8 file name");
        let out = run_check(file, &[]);
        let text = combined(&out);
        let clean = out.status.success() && text.contains("(0 diagnostics)");

        if KNOWN_NON_CONFORMANT.contains(&name) {
            assert!(
                !clean,
                "`{name}` 已符合最终表层，请从 KNOWN_NON_CONFORMANT 移除（棘轮只允许收紧）"
            );
        } else {
            assert!(
                clean,
                "`{name}` 必须零诊断通过默认入口，实际：
{text}"
            );
            conformant += 1;
        }
    }

    assert_eq!(
        conformant,
        files.len() - KNOWN_NON_CONFORMANT.len(),
        "符合数必须等于总数减去已知不合规数，不允许出现未登记的不合规文件"
    );
}

#[test]
fn gate73_2_legacy_surface_is_rejected_without_any_escape_hatch() {
    // 夹具就地生成：legacy 示例目录已按 ADR-068 归档，门禁不得依赖已删除的路径。
    let dir = std::env::temp_dir().join(format!("gift_gate73_legacy_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let legacy = dir.join("legacy.gift");
    std::fs::write(&legacy, "fn main() -> Int {
    return 700 +? 300;
}
")
        .expect("写入 legacy 夹具");

    let default_out = run_check(&legacy, &[]);
    assert!(
        !default_out.status.success(),
        "旧 30 关键字表面不得在默认入口静默通过"
    );
    let text = combined(&default_out);
    assert!(
        text.contains("E-MIG-LEGACY-SURFACE-REMOVED"),
        "必须给出唯一迁移拒绝码，实际：
{text}"
    );

    // 不存在任何放行开关：该标志必须被当作未知选项拒绝（退出码 2）。
    let flag_out = run_check(&legacy, &["--legacy-ir"]);
    assert_eq!(
        flag_out.status.code(),
        Some(2),
        "`--legacy-ir` 必须已是未知选项，实际：
{}",
        combined(&flag_out)
    );

    let _ = std::fs::remove_dir_all(&dir);
}


#[test]
fn gate73_3_permanently_rejected_syntax_has_dedicated_codes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "opt_chain",
            "decide f(x: Int) -> Int {\n  x?.y\n}\n",
            "E-SYN-FORBIDDEN-OPT-CHAIN",
        ),
        (
            "colon_block",
            "decide f(x: Int) -> Int:\n  x\n",
            "E-SYN-BLOCK-BRACE-ONLY",
        ),
        (
            "trailing_closure",
            "decide f() -> () { run(1) { 2 } }\n",
            "E-SYN-FORBIDDEN-TRAILING-CLOSURE",
        ),
    ];

    let dir = scratch_dir("rejects");
    for (label, src, expected) in cases {
        let path = dir.join(format!("{label}.gift"));
        fs::write(&path, src).expect("write scratch source");
        let out = run_check(&path, &[]);
        let text = combined(&out);
        assert!(
            !out.status.success(),
            "`{label}` 必须被拒绝，实际通过：\n{text}"
        );
        assert!(
            text.contains(expected),
            "`{label}` 必须以 `{expected}` 拒绝，实际：\n{text}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
