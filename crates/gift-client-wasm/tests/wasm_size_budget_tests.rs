// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! `SPEC-M6` Lifeline 2 (#27) artifact size budget gate: `< [limits.targets.wasm_client].max_artifact_bytes`
//! (Class 2 default `16_384` bytes = 16 KiB) shared Wasm verifier.
//!
//! Decision basis: `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` §2.2 and §3 (`E-M6-WASM-BUDGET`).
//! The gate must measure byte size on the **actual build artifact**, never via static config inference;
//! when the host lacks the `wasm32-unknown-unknown` target, emit an `HONEST-SKIP` diagnostic instead of a false pass.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Class 2 default size ceiling (16 KiB), corresponding to `gift.toml`
/// `[limits.targets.wasm_client].max_artifact_bytes` (strictly less than).
const DEFAULT_WASM_BUDGET_BYTES: u64 = 16_384;

/// Allows overriding Class 2 `[limits.targets.wasm_client].max_artifact_bytes` via environment variable.
const WASM_BUDGET_ENV_VAR: &str = "GIFT_WASM_CLIENT_MAX_ARTIFACT_BYTES";

/// Build profile used by this gate, corresponding to root `Cargo.toml [profile.gift-wasm-client]`.
const WASM_PROFILE: &str = "gift-wasm-client";

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_root() -> PathBuf {
    crate_root()
        .parent()
        .and_then(Path::parent)
        .expect("crates/gift-client-wasm must reside under <repo>/crates/")
        .to_path_buf()
}

fn parse_u64_budget(raw: &str) -> Result<u64, String> {
    let cleaned: String = raw.trim().chars().filter(|&c| c != '_').collect();
    let val = cleaned
        .parse::<u64>()
        .map_err(|err| format!("invalid Wasm size budget `{raw}`: {err}"))?;
    if val == 0 {
        return Err("Wasm size budget must be greater than 0".to_string());
    }
    Ok(val)
}

/// Parses `[limits.targets.wasm_client].max_artifact_bytes` from `gift.toml` text.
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

/// Resolves the Class 2 size budget by priority:
/// 1. Environment variable `GIFT_WASM_CLIENT_MAX_ARTIFACT_BYTES`;
/// 2. `[limits.targets.wasm_client].max_artifact_bytes` in `gift.toml`;
/// 3. Default `DEFAULT_WASM_BUDGET_BYTES` (`16_384`).
fn resolve_wasm_budget_with(env_val: Option<&str>, toml_text: Option<&str>) -> Result<u64, String> {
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
            "HONEST-SKIP: host does not have rustup target `wasm32-unknown-unknown` installed; \
             cannot measure `{WASM_PROFILE}` artifact size (budget {wasm_budget_bytes} bytes). \
             Gate did not execute and must not be counted as passed."
        );
        return;
    }

    // Dedicated target-dir: avoids lock contention with host `cargo test` and guarantees
    // measurement of this clean build's artifact rather than a stale leftover file.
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
        .unwrap_or_else(|err| panic!("failed to launch `{cargo} build`: {err}"));

    assert!(
        status.success(),
        "`cargo build --profile {WASM_PROFILE} --target wasm32-unknown-unknown` failed; \
         cannot satisfy SPEC-M6 #27 size gate"
    );

    let artifact = build_root
        .join("wasm32-unknown-unknown")
        .join(WASM_PROFILE)
        .join("gift_client_wasm.wasm");
    let size = std::fs::metadata(&artifact)
        .unwrap_or_else(|err| {
            panic!(
                "build succeeded but artifact is missing at {}: {err}",
                artifact.display()
            )
        })
        .len();

    let _ = std::fs::remove_dir_all(&build_root);

    assert!(
        size < wasm_budget_bytes,
        "E-M6-WASM-BUDGET: `gift_client_wasm.wasm` measured {size} bytes \
         >= limit {wasm_budget_bytes} bytes (from `[limits.targets.wasm_client].max_artifact_bytes`, \
         profile={WASM_PROFILE}, exceeded by {} bytes)",
        size.saturating_sub(wasm_budget_bytes)
    );
}

#[test]
fn wasm_size_budget_supports_env_and_toml_class2_overrides() {
    // Default falls back to Class 2 preset 16_384 ([limits.targets.wasm_client].max_artifact_bytes).
    assert_eq!(resolve_wasm_budget_with(None, None).unwrap(), 16_384);

    // Supports override from gift.toml [limits.targets.wasm_client].max_artifact_bytes.
    let toml_cfg = r#"
[limits.targets.wasm_client]
max_artifact_bytes = 24_576
"#;
    assert_eq!(
        resolve_wasm_budget_with(None, Some(toml_cfg)).unwrap(),
        24_576
    );

    // Environment variable override takes precedence over gift.toml config.
    assert_eq!(
        resolve_wasm_budget_with(Some("32_768"), Some(toml_cfg)).unwrap(),
        32_768
    );

    // Zero or invalid numeric values must fail closed.
    assert!(resolve_wasm_budget_with(Some("0"), None).is_err());
    assert!(resolve_wasm_budget_with(Some("not-a-number"), None).is_err());
}

#[test]
fn gift_client_wasm_declares_zero_external_dependencies() {
    let manifest = std::fs::read_to_string(crate_root().join("Cargo.toml"))
        .expect("failed to read crates/gift-client-wasm/Cargo.toml");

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
        "SPEC-M6 §2.2 zero-bloat constraint: `crates/gift-client-wasm` must have zero external dependencies, \
         found {declared:?} (new dependencies directly erode the Wasm size budget; update the spec first)"
    );
}
