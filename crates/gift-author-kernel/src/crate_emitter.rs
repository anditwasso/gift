#![forbid(unsafe_code)]
//! Gift v1.0 Real Runnable Rust Cargo Crate Emitter.
//!
//! Materializes compiled Gift Rust output into a complete, self-contained,
//! immediately compilable Rust 2024 Cargo crate on disk with zero external
//! network dependencies, `#![forbid(unsafe_code)]`, and checked integer
//! runtime helpers.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Configuration for emitting a runnable Rust 2024 Cargo crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmitCrateConfig {
    pub crate_name: String,
    pub out_dir: PathBuf,
    pub emit_main: bool,
}

/// Deterministic report describing the emitted Rust Cargo crate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmitCrateReport {
    pub out_dir: PathBuf,
    pub files_written: Vec<String>,
    pub verified_zero_unsafe: bool,
}

const MAX_CRATE_NAME_LEN: usize = 64;

const RUST_RESERVED_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "Self", "self", "static", "struct", "super", "trait", "true", "try", "type",
    "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Validates that `crate_name` is a safe ASCII Rust identifier with no path
/// traversal or separator characters.
pub fn validate_crate_name(crate_name: &str) -> Result<(), String> {
    if crate_name.is_empty() {
        return Err("crate_name must not be empty".to_owned());
    }
    if crate_name.len() > MAX_CRATE_NAME_LEN {
        return Err(format!(
            "crate_name exceeds maximum length of {MAX_CRATE_NAME_LEN} characters"
        ));
    }
    if crate_name.contains("..")
        || crate_name.contains('/')
        || crate_name.contains('\\')
        || crate_name.contains('\0')
    {
        return Err(format!(
            "crate_name '{crate_name}' rejected: contains forbidden path traversal or separator characters"
        ));
    }
    if crate_name == "_" {
        return Err("crate_name '_' is not a valid crate identifier".to_owned());
    }
    let bytes = crate_name.as_bytes();
    let first = match bytes.first() {
        Some(b) => *b,
        None => return Err("crate_name must not be empty".to_owned()),
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(format!(
            "crate_name '{crate_name}' must start with an ASCII letter or underscore"
        ));
    }
    if !bytes
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(format!(
            "crate_name '{crate_name}' must contain only ASCII letters, digits, or underscores"
        ));
    }
    if RUST_RESERVED_KEYWORDS.contains(&crate_name) {
        return Err(format!(
            "crate_name '{crate_name}' is a reserved Rust keyword"
        ));
    }
    Ok(())
}

/// Strips duplicate crate-level header attributes (`#![crate_name]`,
/// `#![crate_type]`, `#![forbid(unsafe_code)]`) emitted by standalone Rust
/// target generators so the crate builds cleanly under Cargo.
fn strip_duplicate_crate_headers(gift_lib_rs: &str) -> String {
    let mut kept_lines: Vec<&str> = Vec::new();
    for line in gift_lib_rs.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("#![crate_name")
            || trimmed.starts_with("#![crate_type")
            || trimmed.starts_with("#![forbid(unsafe_code)]")
        {
            continue;
        }
        kept_lines.push(line);
    }
    let mut start = 0usize;
    while let Some(line) = kept_lines.get(start) {
        if line.trim().is_empty() {
            start += 1;
        } else {
            break;
        }
    }
    kept_lines[start..].join("\n")
}

/// Deterministic lexical check for the standalone `unsafe` keyword outside
/// comments and string literals.
fn contains_unsafe_keyword(source: &str) -> bool {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // Line comment: // ... \n
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        // Nested block comment: /* ... */
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < len && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth > 0 {
                i = len;
            }
            continue;
        }

        // String literal: "..."
        if b == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }

        // Identifier token
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &bytes[start..i] == b"unsafe" {
                return true;
            }
            continue;
        }

        i += 1;
    }

    false
}

fn render_cargo_toml(crate_name: &str, emit_main: bool) -> String {
    let mut toml = format!(
        "[package]\n\
         name = \"{crate_name}\"\n\
         version = \"0.1.0\"\n\
         edition = \"2024\"\n\
         \n\
         [lib]\n\
         name = \"{crate_name}\"\n\
         path = \"src/lib.rs\"\n"
    );
    if emit_main {
        toml.push_str(&format!(
            "\n[[bin]]\n\
             name = \"{crate_name}\"\n\
             path = \"src/main.rs\"\n"
        ));
    }
    toml.push_str("\n[dependencies]\n");
    toml
}

fn render_lib_rs(cleaned_body: &str) -> String {
    let mut out = String::from(
        "#![forbid(unsafe_code)]\n\
         #![allow(dead_code)]\n\n",
    );

    if !cleaned_body.contains("fn checked_add_i64") {
        out.push_str(
            "/// Safe checked 64-bit integer addition (zero UB, zero silent overflow).\n\
             #[inline]\n\
             pub const fn checked_add_i64(lhs: i64, rhs: i64) -> Option<i64> {\n\
             \x20   lhs.checked_add(rhs)\n\
             }\n\n",
        );
    }
    if !cleaned_body.contains("fn checked_sub_i64") {
        out.push_str(
            "/// Safe checked 64-bit integer subtraction (zero UB, zero silent overflow).\n\
             #[inline]\n\
             pub const fn checked_sub_i64(lhs: i64, rhs: i64) -> Option<i64> {\n\
             \x20   lhs.checked_sub(rhs)\n\
             }\n\n",
        );
    }
    if !cleaned_body.contains("fn checked_mul_i64") {
        out.push_str(
            "/// Safe checked 64-bit integer multiplication (zero UB, zero silent overflow).\n\
             #[inline]\n\
             pub const fn checked_mul_i64(lhs: i64, rhs: i64) -> Option<i64> {\n\
             \x20   lhs.checked_mul(rhs)\n\
             }\n\n",
        );
    }

    if !cleaned_body.is_empty() {
        out.push_str(cleaned_body);
        if !cleaned_body.ends_with('\n') {
            out.push('\n');
        }
    }

    out
}

fn render_main_rs(crate_name: &str) -> String {
    format!(
        "#![forbid(unsafe_code)]\n\n\
         use {crate_name} as gift_crate;\n\n\
         fn main() {{\n\
         \x20   let _ = gift_crate::checked_add_i64(1, 2);\n\
         \x20   println!(\"Gift v1.0 runnable crate `{crate_name}` ready.\");\n\
         }}\n"
    )
}

/// Emits a complete, self-contained, immediately compilable Rust 2024 Cargo
/// crate to `cfg.out_dir` from generated Gift Rust library source.
pub fn emit_runnable_rust_crate(
    gift_lib_rs: &str,
    cfg: &EmitCrateConfig,
) -> Result<EmitCrateReport, String> {
    validate_crate_name(&cfg.crate_name)?;

    let cleaned_body = strip_duplicate_crate_headers(gift_lib_rs);
    if contains_unsafe_keyword(&cleaned_body) {
        return Err(
            "Generated Rust source contains forbidden `unsafe` keyword; refusing to emit crate"
                .to_owned(),
        );
    }

    let cargo_toml = render_cargo_toml(&cfg.crate_name, cfg.emit_main);
    let lib_rs = render_lib_rs(&cleaned_body);
    let verified_zero_unsafe =
        lib_rs.starts_with("#![forbid(unsafe_code)]") && !contains_unsafe_keyword(&cleaned_body);

    let src_dir = cfg.out_dir.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| {
        format!(
            "Failed to create crate directory '{}': {e}",
            src_dir.display()
        )
    })?;

    let mut written_set: BTreeSet<String> = BTreeSet::new();

    let cargo_path = cfg.out_dir.join("Cargo.toml");
    fs::write(&cargo_path, cargo_toml)
        .map_err(|e| format!("Failed to write '{}': {e}", cargo_path.display()))?;
    written_set.insert("Cargo.toml".to_owned());

    let lib_path = src_dir.join("lib.rs");
    fs::write(&lib_path, lib_rs)
        .map_err(|e| format!("Failed to write '{}': {e}", lib_path.display()))?;
    written_set.insert("src/lib.rs".to_owned());

    if cfg.emit_main {
        let main_rs = render_main_rs(&cfg.crate_name);
        let main_path = src_dir.join("main.rs");
        fs::write(&main_path, main_rs)
            .map_err(|e| format!("Failed to write '{}': {e}", main_path.display()))?;
        written_set.insert("src/main.rs".to_owned());
    }

    Ok(EmitCrateReport {
        out_dir: cfg.out_dir.clone(),
        files_written: written_set.into_iter().collect(),
        verified_zero_unsafe,
    })
}

/// Compiles Gift surface source via `crate::rust_target::compile_gift_request_json`
/// and materializes the resulting Rust library into a runnable Cargo crate.
pub fn compile_gift_to_crate(
    gift_source: &str,
    cfg: &EmitCrateConfig,
) -> Result<EmitCrateReport, String> {
    validate_crate_name(&cfg.crate_name)?;

    let request = serde_json::json!({
        "schema": "gift.m1-compile-request/1",
        "locator": format!("{}.gift", cfg.crate_name),
        "crate_name": cfg.crate_name,
        "source": gift_source,
    });
    let request_bytes = serde_json::to_vec(&request)
        .map_err(|e| format!("Failed to serialize Gift compile request: {e}"))?;

    let report_bytes = crate::rust_target::compile_gift_request_json(&request_bytes)
        .map_err(|diag| format!("Gift compilation failed ({}): {}", diag.code, diag.message))?;

    let report_json: serde_json::Value = serde_json::from_slice(&report_bytes)
        .map_err(|e| format!("Failed to parse Gift compile report JSON: {e}"))?;

    let verdict_tag = report_json
        .get("verdict")
        .and_then(|v| v.get("tag"))
        .and_then(serde_json::Value::as_str);

    if verdict_tag != Some("complete") {
        let diag_summary = report_json
            .get("diagnostics")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|d| {
                        let code = d.get("code").and_then(serde_json::Value::as_str)?;
                        let msg = d
                            .get("message")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("");
                        Some(format!("{code}: {msg}"))
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            })
            .unwrap_or_default();
        return Err(format!(
            "Gift compilation did not complete (verdict={:?}): {diag_summary}",
            verdict_tag
        ));
    }

    let artifacts = report_json
        .get("artifacts")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Gift compile report missing artifacts array".to_owned())?;

    let lib_content = artifacts
        .iter()
        .find_map(|artifact| {
            let path = artifact.get("path").and_then(serde_json::Value::as_str)?;
            if path == "lib.rs" || path.ends_with("/lib.rs") {
                artifact.get("content").and_then(serde_json::Value::as_str)
            } else {
                None
            }
        })
        .ok_or_else(|| "Gift compilation completed without producing a lib.rs artifact".to_owned())?;

    emit_runnable_rust_crate(lib_content, cfg)
}
