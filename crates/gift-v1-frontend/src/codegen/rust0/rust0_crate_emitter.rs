// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-MASTERPIECE-CRATE-EMITTER)

//! Publishable Zero-Warning Rust 2024 Crate Emitter for Gift P-1 Rust-0.
//!
//! Bundles a polished Rust-0 module body into a standalone, reproducible,
//! `no_std`-compatible Rust 2024 Cargo crate containing:
//!
//!   `Cargo.toml` with strict `[lints.rust]`, `[lints.clippy]`, full LTO
//!   `[profile.release]`, optional `wasm_cdylib` crate-type, and dual `std` /
//!   `no_std` feature wiring;
//!
//!   `src/lib.rs` prefixed with `#![forbid(unsafe_code)]`,
//!   `#![cfg_attr(not(feature = "std"), no_std)]`, and a canonical module doc header;
//!
//!   `rustfmt.toml` targeting Rust 2024 with `max_width = 100`;
//!
//!   `clippy.toml` pinning the workspace MSRV from Cargo package metadata.

const MANIFEST_CARGO_TOML: &str = "Cargo.toml";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Minimum Supported Rust Version inherited from the workspace Cargo manifest.
pub const CANONICAL_MSRV: &str = env!("CARGO_PKG_RUST_VERSION");

/// Canonical Rust edition enforced by the publishable crate emitter.
pub const CANONICAL_EDITION: &str = "2024";

/// Canonical `rustfmt.toml` line width.
pub const CANONICAL_MAX_WIDTH: usize = 100;

/// Configuration for emitting a publishable zero-warning Rust 2024 crate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CrateEmitConfig {
    pub crate_name: String,
    pub version: String,
    pub edition: String,
    pub no_std_default: bool,
    pub wasm_cdylib: bool,
    pub license: String,
}

impl Default for CrateEmitConfig {
    fn default() -> Self {
        Self {
            crate_name: String::from("gift_generated"),
            version: String::from("0.1.0"),
            edition: String::from(CANONICAL_EDITION),
            no_std_default: false,
            wasm_cdylib: false,
            license: String::from("MPL-2.0"),
        }
    }
}

impl CrateEmitConfig {
    /// Creates a default Rust 2024 publishable crate configuration for `crate_name`.
    #[must_use]
    pub fn new(crate_name: impl Into<String>) -> Self {
        Self {
            crate_name: crate_name.into(),
            ..Self::default()
        }
    }
}

/// Complete set of emitted files forming a publishable Rust 2024 crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedRustCrate {
    pub cargo_toml: String,
    pub lib_rs: String,
    pub rustfmt_toml: String,
    pub clippy_toml: String,
}

impl EmittedRustCrate {
    /// Returns all emitted crate files in deterministic path-sorted order.
    #[must_use]
    pub fn to_file_map(&self) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert(String::from(MANIFEST_CARGO_TOML), self.cargo_toml.clone());
        files.insert(String::from("clippy.toml"), self.clippy_toml.clone());
        files.insert(String::from("rustfmt.toml"), self.rustfmt_toml.clone());
        files.insert(String::from("src/lib.rs"), self.lib_rs.clone());
        files
    }

    /// Returns the combined UTF-8 byte length across all emitted files.
    #[must_use]
    pub fn total_bytes(&self) -> usize {
        self.cargo_toml.len() + self.lib_rs.len() + self.rustfmt_toml.len() + self.clippy_toml.len()
    }
}

/// Converts a Cargo package name (which may contain `-`) into its canonical Rust
/// library identifier (replacing `-` with `_`).
#[must_use]
pub fn canonical_lib_ident(crate_name: &str) -> String {
    crate_name.replace('-', "_")
}

/// Validates a [`CrateEmitConfig`] prior to crate emission.
///
/// # Errors
/// Returns a structured `E-CRATE-*` diagnostic string when the crate name,
/// semver string, edition, or license identifier violates Cargo/Rust 2024 rules.
pub fn validate_crate_emit_config(config: &CrateEmitConfig) -> Result<(), String> {
    validate_crate_name(&config.crate_name)?;
    validate_semver(&config.version)?;
    if config.edition != CANONICAL_EDITION {
        return Err(format!(
            "E-CRATE-EDITION: expected Rust edition `{CANONICAL_EDITION}`, got `{}`",
            config.edition
        ));
    }
    validate_license(&config.license)?;
    Ok(())
}

/// Emits a publishable, zero-warning Rust 2024 crate wrapping `polished_rust0_body`.
///
/// # Errors
/// Returns a structured `E-CRATE-*` error if `config` is invalid or if
/// `polished_rust0_body` is empty after trimming whitespace.
pub fn emit_publishable_rust0_crate(
    config: &CrateEmitConfig,
    polished_rust0_body: &str,
) -> Result<EmittedRustCrate, String> {
    validate_crate_emit_config(config)?;
    if polished_rust0_body.trim().is_empty() {
        return Err(String::from(
            "E-CRATE-EMPTY-BODY: polished Rust-0 module body must be non-empty",
        ));
    }

    let cargo_toml = render_cargo_toml(config);
    let lib_rs = render_lib_rs(config, polished_rust0_body);
    let rustfmt_toml = render_rustfmt_toml();
    let clippy_toml = render_clippy_toml();

    Ok(EmittedRustCrate {
        cargo_toml,
        lib_rs,
        rustfmt_toml,
        clippy_toml,
    })
}

fn render_cargo_toml(config: &CrateEmitConfig) -> String {
    let lib_ident = canonical_lib_ident(&config.crate_name);
    let crate_types = if config.wasm_cdylib {
        "[\"cdylib\", \"rlib\"]"
    } else {
        "[\"rlib\"]"
    };
    let default_features = if config.no_std_default {
        "[]"
    } else {
        "[\"std\"]"
    };

    let mut out = String::with_capacity(768);
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{}\"", config.crate_name);
    let _ = writeln!(out, "version = \"{}\"", config.version);
    let _ = writeln!(out, "edition = \"{}\"", config.edition);
    let _ = writeln!(out, "rust-version = \"{CANONICAL_MSRV}\"");
    let _ = writeln!(out, "license = \"{}\"", config.license);
    let _ = writeln!(
        out,
        "description = \"Publishable zero-warning Rust 2024 crate emitted by Gift Rust-0.\""
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "name = \"{lib_ident}\"");
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    let _ = writeln!(out, "crate-type = {crate_types}");
    let _ = writeln!(out);
    let _ = writeln!(out, "[features]");
    let _ = writeln!(out, "default = {default_features}");
    let _ = writeln!(out, "std = []");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints.rust]");
    let _ = writeln!(out, "unsafe_code = \"forbid\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[lints.clippy]");
    let _ = writeln!(out, "all = \"deny\"");
    let _ = writeln!(out, "pedantic = \"warn\"");
    let _ = writeln!(out);
    let _ = writeln!(out, "[profile.release]");
    let _ = writeln!(out, "lto = \"fat\"");
    let _ = writeln!(out, "codegen-units = 1");
    let _ = writeln!(out, "opt-level = 3");
    let _ = writeln!(out, "strip = \"symbols\"");
    let _ = writeln!(out, "panic = \"abort\"");
    out
}

fn render_lib_rs(config: &CrateEmitConfig, polished_rust0_body: &str) -> String {
    let normalized_body = normalize_rust0_body(polished_rust0_body);
    let feature_mode = if config.no_std_default {
        "no_std by default (opt-in `std` feature)"
    } else {
        "std by default (`--no-default-features` for `no_std`)"
    };

    let mut out = String::with_capacity(normalized_body.len() + 320);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out, "#![cfg_attr(not(feature = \"std\"), no_std)]");
    let _ = writeln!(
        out,
        "//! Publishable Rust 2024 crate `{}` (v{}).",
        config.crate_name, config.version
    );
    let _ = writeln!(out, "//!");
    let _ = writeln!(
        out,
        "//! Generated by the Gift P-1 Rust-0 crate emitter (`@spec(RUST0-MASTERPIECE-CRATE-EMITTER)`)."
    );
    let _ = writeln!(out, "//! Feature mode: {feature_mode}.");
    let _ = writeln!(out);
    out.push_str(&normalized_body);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn render_rustfmt_toml() -> String {
    let mut out = String::with_capacity(128);
    let _ = writeln!(out, "edition = \"{CANONICAL_EDITION}\"");
    let _ = writeln!(out, "max_width = {CANONICAL_MAX_WIDTH}");
    let _ = writeln!(out, "newline_style = \"Unix\"");
    let _ = writeln!(out, "use_field_init_shorthand = true");
    let _ = writeln!(out, "use_try_shorthand = true");
    out
}

fn render_clippy_toml() -> String {
    let mut out = String::with_capacity(32);
    let _ = writeln!(out, "msrv = \"{CANONICAL_MSRV}\"");
    out
}

/// Strips duplicate top-level `#![forbid(unsafe_code)]` and
/// `#![cfg_attr(not(feature = "std"), no_std)]` attributes from a polished Rust-0
/// body, normalizes line endings to LF, trims trailing spaces, and collapses
/// runs of 3+ blank lines.
fn normalize_rust0_body(raw: &str) -> String {
    let lf = raw.replace("\r\n", "\n");
    let mut out = String::with_capacity(lf.len());
    let mut in_leading_header = true;
    let mut blank_run: usize = 0;

    for raw_line in lf.lines() {
        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim();

        if in_leading_header {
            if trimmed.is_empty()
                || trimmed == "#![forbid(unsafe_code)]"
                || trimmed == "#![cfg_attr(not(feature = \"std\"), no_std)]"
            {
                continue;
            }
            in_leading_header = false;
        }

        if trimmed_end.is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(trimmed_end);
            out.push('\n');
        }
    }

    while out.ends_with("\n\n") {
        let _ = out.pop();
    }
    out
}

fn reserved_rust_keywords() -> BTreeSet<&'static str> {
    BTreeSet::from([
        "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
        "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
        "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
        "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type",
        "typeof", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
    ])
}

fn validate_crate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 {
        return Err(String::from(
            "E-CRATE-NAME-LEN: crate_name must be between 1 and 64 ASCII characters",
        ));
    }
    let bytes = name.as_bytes();
    if !bytes.first().is_some_and(u8::is_ascii_lowercase) {
        return Err(format!(
            "E-CRATE-NAME-START: crate_name `{name}` must start with a lowercase ASCII letter"
        ));
    }
    if name.ends_with('-') || name.ends_with('_') {
        return Err(format!(
            "E-CRATE-NAME-END: crate_name `{name}` must not end with `-` or `_`"
        ));
    }
    if name.contains("--") {
        return Err(format!(
            "E-CRATE-NAME-HYPHEN: crate_name `{name}` must not contain consecutive hyphens"
        ));
    }
    for &b in bytes {
        let allowed = b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
        if !allowed {
            return Err(format!(
                "E-CRATE-NAME-CHAR: crate_name `{name}` contains invalid character `{}`",
                char::from(b)
            ));
        }
    }
    let lib_ident = canonical_lib_ident(name);
    if reserved_rust_keywords().contains(lib_ident.as_str()) {
        return Err(format!(
            "E-CRATE-NAME-KEYWORD: crate_name `{name}` collides with Rust keyword `{lib_ident}`"
        ));
    }
    Ok(())
}

fn validate_semver_ext(ext: &str, label: &str, full_version: &str) -> Result<(), String> {
    if ext.is_empty()
        || !ext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return Err(format!(
            "E-CRATE-VERSION: invalid {label} `{ext}` in `{full_version}`"
        ));
    }
    Ok(())
}

fn validate_semver(version: &str) -> Result<(), String> {
    if version.is_empty() {
        return Err(String::from(
            "E-CRATE-VERSION: version must be a valid MAJOR.MINOR.PATCH semver string",
        ));
    }
    let core_part = version
        .split_once('+')
        .map_or(version, |(before_build, _)| before_build);
    let (core, pre_opt) = core_part
        .split_once('-')
        .map_or((core_part, None), |(c, p)| (c, Some(p)));

    let mut parts = core.split('.');
    let Some(major) = parts.next() else {
        return Err(format!("E-CRATE-VERSION: invalid semver `{version}`"));
    };
    let Some(minor) = parts.next() else {
        return Err(format!("E-CRATE-VERSION: invalid semver `{version}`"));
    };
    let Some(patch) = parts.next() else {
        return Err(format!("E-CRATE-VERSION: invalid semver `{version}`"));
    };
    if parts.next().is_some() {
        return Err(format!(
            "E-CRATE-VERSION: semver `{version}` has more than 3 numeric components"
        ));
    }
    for seg in [major, minor, patch] {
        if seg.is_empty() || !seg.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "E-CRATE-VERSION: non-numeric semver component `{seg}` in `{version}`"
            ));
        }
    }
    if let Some(pre) = pre_opt {
        validate_semver_ext(pre, "prerelease tag", version)?;
    }
    if let Some((_, build)) = version.split_once('+') {
        validate_semver_ext(build, "build metadata", version)?;
    }
    Ok(())
}

fn validate_license(license: &str) -> Result<(), String> {
    if license.trim().is_empty() {
        return Err(String::from(
            "E-CRATE-LICENSE: SPDX license expression must be non-empty",
        ));
    }
    for ch in license.chars() {
        if ch == '"' || ch == '\\' || ch.is_control() {
            return Err(format!(
                "E-CRATE-LICENSE: license `{license}` contains disallowed TOML/control character"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_RUST0_BODY: &str = r#"pub const fn add_u64(a: u64, b: u64) -> u64 {
    a.saturating_add(b)
}
"#;

    #[test]
    fn test_emit_default_std_crate_complete_artifacts() {
        let cfg = CrateEmitConfig::new("gift-ledger-core");
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, SAMPLE_RUST0_BODY) else {
            panic!("expected valid default crate emission");
        };

        assert!(
            crate_bundle
                .cargo_toml
                .contains("name = \"gift-ledger-core\"")
        );
        assert!(crate_bundle.cargo_toml.contains("version = \"0.1.0\""));
        assert!(crate_bundle.cargo_toml.contains("edition = \"2024\""));
        let expected_rust_version = format!("rust-version = \"{CANONICAL_MSRV}\"");
        assert!(
            crate_bundle
                .cargo_toml
                .contains(expected_rust_version.as_str())
        );
        assert!(crate_bundle.cargo_toml.contains("license = \"MPL-2.0\""));
        assert!(
            crate_bundle
                .cargo_toml
                .contains("name = \"gift_ledger_core\"")
        );
        assert!(crate_bundle.cargo_toml.contains("crate-type = [\"rlib\"]"));
        assert!(crate_bundle.cargo_toml.contains("default = [\"std\"]"));
        assert!(crate_bundle.cargo_toml.contains("std = []"));
        assert!(
            crate_bundle
                .cargo_toml
                .contains("[lints.rust]\nunsafe_code = \"forbid\"")
        );
        assert!(
            crate_bundle
                .cargo_toml
                .contains("[lints.clippy]\nall = \"deny\"\npedantic = \"warn\"")
        );
        assert!(crate_bundle.cargo_toml.contains("lto = \"fat\""));
        assert!(crate_bundle.cargo_toml.contains("codegen-units = 1"));
        assert!(crate_bundle.cargo_toml.contains("opt-level = 3"));
        assert!(crate_bundle.cargo_toml.contains("strip = \"symbols\""));
        assert!(crate_bundle.cargo_toml.contains("panic = \"abort\""));

        assert!(crate_bundle.lib_rs.starts_with(
            "#![forbid(unsafe_code)]\n#![cfg_attr(not(feature = \"std\"), no_std)]\n//!"
        ));
        assert!(crate_bundle.lib_rs.contains("pub const fn add_u64"));

        assert!(crate_bundle.rustfmt_toml.contains("edition = \"2024\""));
        assert!(crate_bundle.rustfmt_toml.contains("max_width = 100"));
        assert_eq!(
            crate_bundle.clippy_toml,
            format!("msrv = \"{CANONICAL_MSRV}\"\n")
        );
    }

    #[test]
    fn test_emit_no_std_default_feature_wiring() {
        let cfg = CrateEmitConfig {
            crate_name: String::from("gift_embedded_kernel"),
            version: String::from("1.2.3"),
            edition: String::from("2024"),
            no_std_default: true,
            wasm_cdylib: false,
            license: String::from("Apache-2.0 OR MIT"),
        };
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, SAMPLE_RUST0_BODY) else {
            panic!("expected valid no_std crate emission");
        };

        assert!(crate_bundle.cargo_toml.contains("default = []"));
        assert!(crate_bundle.cargo_toml.contains("std = []"));
        assert!(
            crate_bundle
                .cargo_toml
                .contains("license = \"Apache-2.0 OR MIT\"")
        );
        assert!(crate_bundle.lib_rs.contains("no_std by default"));
        assert!(
            crate_bundle
                .lib_rs
                .contains("#![cfg_attr(not(feature = \"std\"), no_std)]")
        );
    }

    #[test]
    fn test_emit_wasm_cdylib_crate_type() {
        let cfg = CrateEmitConfig {
            crate_name: String::from("gift-wasm-edge"),
            version: String::from("0.4.0-rc.1"),
            edition: String::from("2024"),
            no_std_default: true,
            wasm_cdylib: true,
            license: String::from("MIT"),
        };
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, SAMPLE_RUST0_BODY) else {
            panic!("expected valid wasm cdylib crate emission");
        };

        assert!(
            crate_bundle
                .cargo_toml
                .contains("name = \"gift_wasm_edge\"")
        );
        assert!(
            crate_bundle
                .cargo_toml
                .contains("crate-type = [\"cdylib\", \"rlib\"]")
        );
        assert!(crate_bundle.cargo_toml.contains("version = \"0.4.0-rc.1\""));
    }

    #[test]
    fn test_deduplicates_existing_inner_crate_attributes() {
        let body_with_headers = concat!(
            "#![forbid(unsafe_code)]\n",
            "#![cfg_attr(not(feature = \"std\"), no_std)]\n",
            "\n",
            "pub const fn identity(x: i64) -> i64 { x }\n"
        );
        let cfg = CrateEmitConfig::new("gift_dedup");
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, body_with_headers) else {
            panic!("expected deduplicated emission to succeed");
        };

        assert_eq!(
            crate_bundle
                .lib_rs
                .matches("#![forbid(unsafe_code)]")
                .count(),
            1
        );
        assert_eq!(
            crate_bundle
                .lib_rs
                .matches("#![cfg_attr(not(feature = \"std\"), no_std)]")
                .count(),
            1
        );
        assert!(crate_bundle.lib_rs.contains("pub const fn identity"));
    }

    #[test]
    fn test_rejects_invalid_crate_names_and_keywords() {
        let invalid_names = [
            "",
            "UpperCase",
            "9leading_digit",
            "trailing-hyphen-",
            "trailing_under_",
            "double--hyphen",
            "has space",
            "fn",
            "crate",
            "gen",
        ];
        for bad in invalid_names {
            let cfg = CrateEmitConfig::new(bad);
            let res = emit_publishable_rust0_crate(&cfg, SAMPLE_RUST0_BODY);
            assert!(res.is_err(), "expected crate_name `{bad}` to be rejected");
        }
    }

    #[test]
    fn test_rejects_invalid_semver_edition_license_and_empty_body() {
        let mut bad_ver = CrateEmitConfig::new("gift_ok");
        bad_ver.version = String::from("1.0");
        assert!(emit_publishable_rust0_crate(&bad_ver, SAMPLE_RUST0_BODY).is_err());

        let mut bad_ed = CrateEmitConfig::new("gift_ok");
        bad_ed.edition = String::from("2021");
        assert!(emit_publishable_rust0_crate(&bad_ed, SAMPLE_RUST0_BODY).is_err());

        let mut bad_lic = CrateEmitConfig::new("gift_ok");
        bad_lic.license = String::from("MIT\"\n[evil]");
        assert!(emit_publishable_rust0_crate(&bad_lic, SAMPLE_RUST0_BODY).is_err());

        let ok_cfg = CrateEmitConfig::new("gift_ok");
        assert!(emit_publishable_rust0_crate(&ok_cfg, "   \n\t\n").is_err());
    }

    #[test]
    fn test_to_file_map_is_deterministic_btreemap_layout() {
        let cfg = CrateEmitConfig::new("gift_layout_check");
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, SAMPLE_RUST0_BODY) else {
            panic!("expected valid emission");
        };

        let files = crate_bundle.to_file_map();
        let keys: Vec<&str> = files.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            vec!["Cargo.toml", "clippy.toml", "rustfmt.toml", "src/lib.rs"]
        );
        let sum_bytes: usize = files.values().map(String::len).sum();
        assert_eq!(crate_bundle.total_bytes(), sum_bytes);
    }

    #[test]
    fn test_normalizes_crlf_and_trailing_whitespace_in_lib_rs() {
        let messy_body = "pub const fn one() -> u64 {   \r\n    1   \r\n}\r\n\r\n\r\n\r\npub const fn two() -> u64 {\r\n    2\r\n}\r\n";
        let cfg = CrateEmitConfig::new("gift_norm");
        let Ok(crate_bundle) = emit_publishable_rust0_crate(&cfg, messy_body) else {
            panic!("expected normalized emission to succeed");
        };

        assert!(!crate_bundle.lib_rs.contains('\r'));
        assert!(!crate_bundle.lib_rs.contains("\n\n\n"));
        for line in crate_bundle.lib_rs.lines() {
            assert_eq!(
                line,
                line.trim_end(),
                "line has trailing whitespace: {line:?}"
            );
        }
        assert!(crate_bundle.lib_rs.ends_with('\n'));
    }
}
