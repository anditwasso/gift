// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! `SPEC-M6` 生命线 2（#27）体积硬红线门禁：`< 16 KiB` 共享 Wasm 校验器。
//!
//! 决策依据：`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` §2.2 与 §3（`E-M6-WASM-BUDGET`）。
//! 门禁必须在**真实构建产物**上测量字节数，不接受任何静态配置推断；
//! 宿主缺少 `wasm32-unknown-unknown` 目标时输出 `HONEST-SKIP` 诊断而非伪绿。

use std::path::{Path, PathBuf};
use std::process::Command;

/// 16 KiB —— `SPEC-M6` 冻结体积上限（严格小于）。
const WASM_BUDGET_BYTES: u64 = 16_384;

/// 门禁采用的构建档位，对应根 `Cargo.toml [profile.gift-wasm-client]`。
const WASM_PROFILE: &str = "gift-wasm-client";

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> PathBuf {
    crate_root()
        .parent()
        .and_then(Path::parent)
        .expect("crates/gift-client-wasm 必须位于 <repo>/crates/ 之下")
        .to_path_buf()
}

fn wasm_target_installed() -> bool {
    let output = match Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
    {
        Ok(out) => out,
        Err(_) => return false,
    };
    if !output.status.success() {
        return false;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.trim() == "wasm32-unknown-unknown")
}

#[test]
fn gift_client_wasm_artifact_stays_under_16_kib() {
    if !wasm_target_installed() {
        eprintln!(
            "HONEST-SKIP: 宿主未安装 rustup target `wasm32-unknown-unknown`，\
             无法测量 `{WASM_PROFILE}` 产物体积。本门禁未执行，不得记为通过。"
        );
        return;
    }

    // 独立 target-dir：避免与宿主 `cargo test` 的构建目录争用锁，且保证测量对象就是
    // 本次干净构建的产物，而非上一次遗留的陈旧文件。
    let build_root = std::env::temp_dir().join(format!(
        "gift_m6_wasm_budget_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&build_root);

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(&cargo)
        .current_dir(repo_root())
        .args([
            "build",
            "-p",
            "gift-client-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            WASM_PROFILE,
            "--offline",
        ])
        .arg("--target-dir")
        .arg(&build_root)
        .status()
        .unwrap_or_else(|err| panic!("无法启动 `{cargo} build`：{err}"));

    assert!(
        status.success(),
        "`cargo build --profile {WASM_PROFILE} --target wasm32-unknown-unknown` 失败，\
         无法履行 SPEC-M6 #27 体积门禁"
    );

    let artifact = build_root
        .join("wasm32-unknown-unknown")
        .join(WASM_PROFILE)
        .join("gift_client_wasm.wasm");
    let size = std::fs::metadata(&artifact)
        .unwrap_or_else(|err| panic!("构建成功但产物缺失 {}：{err}", artifact.display()))
        .len();

    let _ = std::fs::remove_dir_all(&build_root);

    assert!(
        size < WASM_BUDGET_BYTES,
        "E-M6-WASM-BUDGET: `gift_client_wasm.wasm` 实测 {size} bytes \
         ≥ 上限 {WASM_BUDGET_BYTES} bytes（profile={WASM_PROFILE}，超出 {} bytes）",
        size.saturating_sub(WASM_BUDGET_BYTES)
    );
}

#[test]
fn gift_client_wasm_declares_zero_external_dependencies() {
    let manifest = std::fs::read_to_string(crate_root().join("Cargo.toml"))
        .expect("读取 crates/gift-client-wasm/Cargo.toml 失败");

    let mut in_deps = false;
    let mut declared: Vec<String> = Vec::new();
    for raw in manifest.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            in_deps = matches!(
                line,
                "[dependencies]"
                    | "[build-dependencies]"
                    | "[target.'cfg(target_arch = \"wasm32\")'.dependencies]"
            );
            continue;
        }
        if in_deps {
            declared.push(line.to_string());
        }
    }

    assert!(
        declared.is_empty(),
        "SPEC-M6 §2.2 零膨胀约束：`crates/gift-client-wasm` 必须保持零外部依赖，\
         实测声明了 {declared:?}（新增依赖会直接侵蚀 16 KiB 预算，须先修订规范再改实现）"
    );
}
