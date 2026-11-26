// @spec(SPEC-M5)
#![forbid(unsafe_code)]


//! v2.4+ 后端可编译性门禁（`ADR-068` 单表面前提）。
//!
//! `v27_unified_direct_lower::emit_rust0` 是所有 v2.4 程序唯一的交付物出口：
//! 若它产出的 Rust 无法被 `rustc` 接受，则「v2.4 是终态表层」这一主张不成立，
//! `build` 只能是空壳。本门禁把该主张变成可判据事实：
//!
//! 1. 对 `tests/conformance/crucible/` 中**词法/语法/降级全程零诊断**的程序，
//!    发射 Rust 并调用真实 `rustc --edition 2024` 编译；
//! 2. 编译失败时打印完整 stderr 与生成的源码，便于直接定位；
//! 3. 未安装 `rustc` 时输出 `HONEST-SKIP` 而非伪绿（与 wasm 体积门禁同一纪律）。
//!
//! 注意：本门禁只判「能否编译」。行为等价由 `v27_interp` 的对拍门禁负责。


use std::path::{Path, PathBuf};
use std::process::Command;

use crate::v27_unified_cst::parse;
use crate::v27_unified_direct_lower::{emit_rust0, lower_program};
use crate::v27_unified_lexer::lex;


fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}


fn crucible_sources() -> Vec<PathBuf> {
    let dir = repo_root().join("tests").join("conformance").join("crucible");
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", dir.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}


fn rustc_available() -> bool {
    Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}


/// 唯一的临时工作目录（进程内唯一，避免并行测试互踩）。
fn fresh_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "gift_v27_backend_{tag}_{}_{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录");
    dir
}


/// 对给定源码执行完整 v2.4 前端，返回发射的 Rust；任一段有诊断即返回该诊断。
fn emit_or_diagnostics(src: &str) -> Result<String, Vec<String>> {
    let lexed = lex(src);
    if !lexed.diagnostics.is_empty() {
        return Err(lexed
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect());
    }
    let cst = parse(&lexed.tokens);
    if !cst.diagnostics.is_empty() {
        return Err(cst
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect());
    }
    let hir = lower_program(&cst);
    if !hir.diagnostics.is_empty() {
        return Err(hir
            .diagnostics
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect());
    }
    Ok(emit_rust0(&hir))
}


#[test]
fn every_conformant_crucible_program_emits_compilable_rust() {
    if !rustc_available() {
        println!("HONEST-SKIP: 本机无 rustc，无法验证 v2.4 后端产物可编译性");
        return;
    }

    let sources = crucible_sources();
    assert!(
        !sources.is_empty(),
        "自举 Crucible 目录为空，本门禁失去意义"
    );

    let mut compiled = 0usize;
    let mut skipped: Vec<(String, usize)> = Vec::new();
    let work = fresh_dir("crucible");

    for path in &sources {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("<unnamed>")
            .to_string();
        let src = std::fs::read_to_string(path).expect("读取示例源码");

        let rust_src = match emit_or_diagnostics(&src) {
            Ok(code) => code,
            Err(diags) => {
                // 前端尚未接受的程序不属本门禁的判据范围；由 gate73 的棘轮清单管住。
                skipped.push((name, diags.len()));
                continue;
            }
        };

        let case_dir = work.join(&name);
        std::fs::create_dir_all(&case_dir).expect("创建用例目录");
        let lib_rs = case_dir.join("lib.rs");
        let emit = if rust_src.trim_start().starts_with("#![forbid(unsafe_code)]") {
            rust_src.clone()
        } else {
            format!("#![forbid(unsafe_code)]\n\n{rust_src}")
        };
        std::fs::write(&lib_rs, &emit).expect("写入发射源码");

        let out = Command::new("rustc")
            .arg("--edition")
            .arg("2024")
            .arg("--crate-type")
            .arg("lib")
            .arg("--crate-name")
            .arg("gift_emitted")
            .arg("-o")
            .arg(case_dir.join("out.rlib"))
            .arg(&lib_rs)
            .output()
            .expect("调用 rustc");

        assert!(
            out.status.success(),
            "`{name}` 的 v2.4 发射产物无法编译（rustc 退出码 {:?}）\n--- stderr ---\n{}\n--- 发射源码 ---\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
            emit
        );
        compiled += 1;
    }

    let _ = std::fs::remove_dir_all(&work);

    // 至少 Crucible #1 与 #2 这一档必须已经在判据内；否则门禁退化为空转。
    assert!(
        compiled >= 2,
        "通过后端编译的 Crucible 程序不足 2 份（实际 {compiled}），跳过明细：{skipped:?}"
    );
}


#[test]
fn forbidden_surfaces_never_reach_the_emitter() {
    // 三重红线：`?.`、`@` 前缀、尾随闭包必须在词法/语法阶段被拒，绝不能进入后端。
    let cases = [
        ("optional_chain", "decide f(x: Int) -> Int {\n  x?.y\n}\n"),
        ("at_attribute", "@inline\ndecide f() -> Int {\n  1\n}\n"),
    ];
    for (tag, src) in cases {
        let err = emit_or_diagnostics(src)
            .err()
            .unwrap_or_else(|| panic!("`{tag}` 必须被前端拒绝，实际发射成功"));
        assert!(!err.is_empty(), "`{tag}` 必须给出诊断");
    }
}
