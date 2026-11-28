//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use super::ManifestError;
use super::toml_values::{parse_string_literal, split_key_value, strip_toml_comment};

/// Offline lockfile (`gift.lock`) pinning deterministic SHA-256 content digests
/// for every file in a Gift workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GiftLockfile {
    pub format_version: u32,
    pub entries: BTreeMap<String, String>,
    pub root_digest: String,
}

impl GiftLockfile {
    /// Generates a deterministic `GiftLockfile` for the given `path -> content` map.
    pub fn generate_lockfile(files: &BTreeMap<String, String>) -> Self {
        generate_lockfile(files)
    }

    /// Verifies that `files` matches this lockfile with zero drift.
    ///
    /// Returns `E-PKG-LOCK-DRIFT` on any missing file, extra file, content digest
    /// mismatch, or tampered `root_digest`.
    pub fn verify_lockfile(&self, files: &BTreeMap<String, String>) -> Result<(), ManifestError> {
        if self.format_version != 1 {
            return Err(ManifestError::lock_drift(format!(
                "unsupported gift.lock format version {}",
                self.format_version
            )));
        }

        for expected_path in self.entries.keys() {
            if !files.contains_key(expected_path) {
                return Err(ManifestError::lock_drift(format!(
                    "locked file '{expected_path}' is missing from workspace"
                )));
            }
        }

        for actual_path in files.keys() {
            if !self.entries.contains_key(actual_path) {
                return Err(ManifestError::lock_drift(format!(
                    "unexpected unlocked file '{actual_path}' found in workspace"
                )));
            }
        }

        for (path, content) in files {
            let expected_digest = self.entries.get(path).ok_or_else(|| {
                ManifestError::lock_drift(format!("missing lock entry for '{path}'"))
            })?;
            let actual_digest = compute_deterministic_digest(content.as_bytes());
            if &actual_digest != expected_digest {
                return Err(ManifestError::lock_drift(format!(
                    "content digest drift for '{path}': expected {expected_digest}, got {actual_digest}"
                )));
            }
        }

        let expected_root = compute_root_digest(&self.entries);
        if self.root_digest != expected_root {
            return Err(ManifestError::lock_drift(format!(
                "lockfile root digest drift: expected {expected_root}, got {}",
                self.root_digest
            )));
        }

        Ok(())
    }

    /// Serializes the lockfile into a deterministic canonical `gift.lock` text format.
    pub fn to_lock_string(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("version = {}\n", self.format_version));
        out.push_str(&format!("root_digest = \"{}\"\n", self.root_digest));
        for (path, digest) in &self.entries {
            out.push_str(&format!("file \"{path}\" = \"{digest}\"\n"));
        }
        out
    }

    /// Parses a canonical `gift.lock` text representation back into a `GiftLockfile`.
    pub fn parse_lock_string(input: &str) -> Result<Self, ManifestError> {
        let mut format_version: Option<u32> = None;
        let mut root_digest: Option<String> = None;
        let mut entries: BTreeMap<String, String> = BTreeMap::new();

        for (idx, raw_line) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("version") {
                let tmp_ver = format!("version{rest}");
                let (_, val) = split_key_value(&tmp_ver, line_no)?;
                let parsed = val.parse::<u32>().map_err(|_| {
                    ManifestError::parse(line_no, format!("invalid lockfile version '{val}'"))
                })?;
                format_version = Some(parsed);
            } else if let Some(rest) = line.strip_prefix("root_digest") {
                let tmp_dig = format!("root_digest{rest}");
                let (_, val) = split_key_value(&tmp_dig, line_no)?;
                root_digest = Some(parse_string_literal(val, line_no)?);
            } else if let Some(rest) = line.strip_prefix("file ") {
                let (path_raw, digest_raw) = split_key_value(rest.trim(), line_no)?;
                let path = parse_string_literal(path_raw, line_no)?;
                let digest = parse_string_literal(digest_raw, line_no)?;
                if entries.insert(path.clone(), digest).is_some() {
                    return Err(ManifestError::parse(
                        line_no,
                        format!("duplicate lockfile entry for '{path}'"),
                    ));
                }
            } else {
                return Err(ManifestError::parse(
                    line_no,
                    format!("unexpected gift.lock directive '{line}'"),
                ));
            }
        }

        Ok(Self {
            format_version: format_version.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'version' field")
            })?,
            entries,
            root_digest: root_digest.ok_or_else(|| {
                ManifestError::parse_global("gift.lock missing required 'root_digest' field")
            })?,
        })
    }
}

/// Generates a deterministic `GiftLockfile` over a sorted `BTreeMap<path, content>`.
pub fn generate_lockfile(files: &BTreeMap<String, String>) -> GiftLockfile {
    let mut entries = BTreeMap::new();
    for (path, content) in files {
        let digest = compute_deterministic_digest(content.as_bytes());
        entries.insert(path.clone(), digest);
    }
    let root_digest = compute_root_digest(&entries);
    GiftLockfile {
        format_version: 1,
        entries,
        root_digest,
    }
}

fn compute_root_digest(entries: &BTreeMap<String, String>) -> String {
    let mut canonical = Vec::new();
    for (path, digest) in entries {
        canonical.extend_from_slice(path.as_bytes());
        canonical.push(0x00);
        canonical.extend_from_slice(digest.as_bytes());
        canonical.push(b'\n');
    }
    compute_deterministic_digest(&canonical)
}

/// Computes a deterministic 256-bit SHA-256 content digest via `sha2` formatted as `sha256:<64 hex chars>`.
pub fn compute_deterministic_digest(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(bytes);
    format!(
        "sha256:{}",
        digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    )
}
