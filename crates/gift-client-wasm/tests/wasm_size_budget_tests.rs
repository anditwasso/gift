// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! `SPEC-M6` 生命线 2（#27）体积红线门禁：`< [limits.targets.wasm_client].max_artifact_bytes`
//! （Class 2 默认 `16_384` bytes = 16 KiB）共享 Wasm 校验器。
//!
//! 决策依据：`docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` §2.2 与 §3（`E-M6-WASM-BUDGET`）。
//! 门禁必须在**真实构建产物**上测量字节数，不接受任何静态配置推断；
//! 宿主缺少 `wasm32-unknown-unknown` 目标时输出 `HONEST-SKIP` 诊断而非伪绿。

use std::path::{Path, PathBuf};
use std::process::Command;

/// Class 2 默认体积上限（16 KiB），对应 `gift.toml` 中
/// `[limits.targets.wasm_client].max_artifact_bytes`（严格小于）。
const DEFAULT_WASM_BUDGET_BYTES: u64 = 16_384;

/// 允许通过环境变量覆盖 Class 2 `[limits.targets.wasm_client].max_artifact_bytes`。
const WASM_BUDGET_ENV_VAR: &str = "GIFT_WASM_CLIENT_MAX_ARTIFACT_BYTES";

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

fn parse_u64_budget(raw: &str) -> Result<u64, String> {
    let cleaned: String = raw.trim().chars().filter(|&c| c != '_').collect();
    let val = cleaned
        .parse::<u64>()
        .map_err(|err| format!("无效的 Wasm 体积预算 `{raw}`：{err}"))?;
    if val == 0 {
        return Err("Wasm 体积预算必须大于 0".to_string());
    }
    Ok(val)
}

/// 从 `gift.toml` 文本解析 `[limits.targets.wasm_client].max_artifact_bytes`。
fn parse_wasm_budget_from_toml(toml_text: &str) -> Option<Result<u64, String>> {
    let mut in_section = false;
    for raw_line in toml_text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = line[1..line.len() - 1].trim();
            in_section = header == "limits.targets.wasm_client";
            continue;
        }
        if in_section
            && let Some((key, val)) = line.split_once('=')
            && key.trim() == "max_artifact_bytes"
        {
            return Some(parse_u64_budget(val));
        }
    }
    None
}

/// 按优先级解析 Class 2 体积预算：
/// 1. 环境变量 `GIFT_WASM_CLIENT_MAX_ARTIFACT_BYTES`；
/// 2. `gift.toml` 中的 `[limits.targets.wasm_client].max_artifact_bytes`；
/// 3. 默认值 `DEFAULT_WASM_BUDGET_BYTES`（`16_384`）。
fn resolve_wasm_budget_with(
    env_val: Option<&str>,
    toml_text: Option<&str>,
) -> Result<u64, String> {
    if let Some(raw) = env_val
        && !raw.trim().is_empty()
    {
        return parse_u64_budget(raw);
    }
    if let Some(text) = toml_text
        && let Some(parsed) = parse_wasm_budget_from_toml(text)
    {
        return parsed;
    }
    Ok(DEFAULT_WASM_BUDGET_BYTES)
}

fn resolve_wasm_budget_bytes() -> u64 {
    let env_val = std::env::var(WASM_BUDGET_ENV_VAR).ok();
    let toml_text = std::fs::read_to_string(repo_root().join("gift.toml")).ok();
    resolve_wasm_budget_with(env_val.as_deref(), toml_text.as_deref())
        .unwrap_or_else(|err| panic!("E-M6-WASM-BUDGET-CONFIG: {err}"))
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
    let wasm_budget_bytes = resolve_wasm_budget_bytes();

    if !wasm_target_installed() {
        eprintln!(
            "HONEST-SKIP: 宿主未安装 rustup target `wasm32-unknown-unknown`，\
             无法测量 `{WASM_PROFILE}` 产物体积（当前预算 {wasm_budget_bytes} bytes）。\
             本门禁未执行，不得记为通过。"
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
        size < wasm_budget_bytes,
        "E-M6-WASM-BUDGET: `gift_client_wasm.wasm` 实测 {size} bytes \
         ≥ 上限 {wasm_budget_bytes} bytes（来自 `[limits.targets.wasm_client].max_artifact_bytes`，\
         profile={WASM_PROFILE}，超出 {} bytes）",
        size.saturating_sub(wasm_budget_bytes)
    );
}

#[test]
fn wasm_size_budget_supports_env_and_toml_class2_overrides() {
    // 默认回退至 Class 2 预设值 16_384（[limits.targets.wasm_client].max_artifact_bytes）。
    assert_eq!(resolve_wasm_budget_with(None, None).unwrap(), 16_384);

    // 支持从 gift.toml 的 [limits.targets.wasm_client].max_artifact_bytes 覆盖。
    let toml_cfg = r#"
[limits.targets.wasm_client]
max_artifact_bytes = 24_576
"#;
    assert_eq!(
        resolve_wasm_budget_with(None, Some(toml_cfg)).unwrap(),
        24_576
    );

    // 环境变量覆盖优先级高于 gift.toml 配置。
    assert_eq!(
        resolve_wasm_budget_with(Some("32_768"), Some(toml_cfg)).unwrap(),
        32_768
    );

    // 0 或非法数值必须 fail-closed 拒绝。
    assert!(resolve_wasm_budget_with(Some("0"), None).is_err());
    assert!(resolve_wasm_budget_with(Some("not-a-number"), None).is_err());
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
         实测声明了 {declared:?}（新增依赖会直接侵蚀 Wasm 体积预算，须先修订规范再改实现）"
    );
}
