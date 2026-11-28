//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Path, package-name, lockfile-integrity, and diamond-dependency validation.

use std::collections::{BTreeMap, BTreeSet};

use crate::workspace_manifest::GiftLockfile;

use super::PackageDepPin;

/// Validates that `raw` is a safe relative path confined inside the workspace root (RT-09).
///
/// Rejects empty paths, NUL/control bytes, absolute paths (`/`, `\`, Windows drive prefixes),
/// and any `..` parent-directory traversal component.
pub fn validate_safe_rel_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("E-PKG-PATH-TRAVERSAL: empty path is forbidden".to_string());
    }
    if trimmed.bytes().any(|b| b == 0 || b < 0x20) {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: path '{}' contains illegal control or NUL byte",
            raw
        ));
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: absolute path '{}' is forbidden",
            raw
        ));
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: drive-qualified absolute path '{}' is forbidden",
            raw
        ));
    }
    let normalized = trimmed.replace('\\', "/");
    let mut clean_parts: Vec<&str> = Vec::new();
    for segment in normalized.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(format!(
                "E-PKG-PATH-TRAVERSAL: parent directory traversal '..' in path '{}' is forbidden",
                raw
            ));
        }
        clean_parts.push(segment);
    }
    if clean_parts.is_empty() {
        return Err(format!(
            "E-PKG-PATH-TRAVERSAL: path '{}' resolves to empty relative path",
            raw
        ));
    }
    Ok(clean_parts.join("/"))
}

/// Validates a Gift package or dependency name (RT-09).
///
/// Requires 1..=64 ASCII bytes, starting with an ASCII letter, containing only
/// ASCII alphanumerics, `-`, or `_`. Rejects empty names, whitespace, path separators,
/// `..`, quotes, and control characters.
pub fn validate_package_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' must be 1..=64 ASCII bytes",
            name
        ));
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("E-PKG-INVALID-NAME: package/dependency name cannot be empty".to_string());
    };
    if !first.is_ascii_alphabetic() {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' must start with an ASCII letter",
            name
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(format!(
            "E-PKG-INVALID-NAME: package/dependency name '{}' contains illegal characters",
            name
        ));
    }
    Ok(())
}

/// Returns `true` iff `digest` is a valid 64-character hexadecimal SHA-256/BLAKE3 hash.
pub fn is_valid_hex_digest(s: &str) -> bool {
    let trimmed = s.trim();
    let hex = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("blake3:"))
        .unwrap_or(trimmed);
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Validates `GiftLockfile` structural integrity and ensures every required entry has
/// a valid, non-empty 64-hex hash and a safe relative path (RT-09).
pub fn validate_lockfile_integrity(
    lockfile: &GiftLockfile,
    required_entries: &BTreeSet<String>,
) -> Result<(), String> {
    if lockfile.format_version != 1 {
        return Err(format!(
            "E-PKG-LOCK-INTEGRITY: unsupported gift.lock format version {}",
            lockfile.format_version
        ));
    }
    if !is_valid_hex_digest(&lockfile.root_digest) {
        return Err(format!(
            "E-PKG-LOCK-INTEGRITY: missing or malformed root_digest '{}'",
            lockfile.root_digest
        ));
    }
    if lockfile.entries.is_empty() {
        return Err("E-PKG-LOCK-INTEGRITY: gift.lock contains zero entries".to_string());
    }
    for (entry_path, digest) in &lockfile.entries {
        validate_safe_rel_path(entry_path).map_err(|err| {
            format!("E-PKG-LOCK-INTEGRITY: invalid lockfile path '{entry_path}': {err}")
        })?;
        if !is_valid_hex_digest(digest) {
            return Err(format!(
                "E-PKG-LOCK-INTEGRITY: entry '{entry_path}' has missing or invalid hash '{digest}'"
            ));
        }
    }
    for required in required_entries {
        if !lockfile.entries.contains_key(required) {
            return Err(format!(
                "E-PKG-LOCK-INTEGRITY: required entry '{required}' is missing hash pin in gift.lock"
            ));
        }
    }
    Ok(())
}

/// Verifies both lockfile structural/hash integrity and exact content digest equality against `lock_inputs`.
pub fn verify_workspace_lockfile(
    lockfile: &GiftLockfile,
    lock_inputs: &BTreeMap<String, String>,
) -> Result<(), String> {
    let required: BTreeSet<String> = lock_inputs.keys().cloned().collect();
    validate_lockfile_integrity(lockfile, &required)?;
    lockfile
        .verify_lockfile(lock_inputs)
        .map_err(|err| format!("E-PKG-LOCK-INTEGRITY: {err}"))
}

fn parse_semver_major_minor(raw: &str) -> Option<(u64, u64)> {
    let trimmed = raw
        .trim()
        .trim_start_matches('^')
        .trim_start_matches('~')
        .trim_start_matches(">=")
        .trim_start_matches("<=")
        .trim_start_matches('=')
        .trim_start_matches('>')
        .trim_start_matches('<')
        .trim();
    let mut parts = trimmed.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = match parts.next() {
        Some(m) => m
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or("0")
            .parse()
            .ok()?,
        None => 0,
    };
    Some((major, minor))
}

fn versions_are_diamond_compatible(a: &str, b: &str) -> bool {
    let ta = a.trim();
    let tb = b.trim();
    if ta == tb {
        return true;
    }
    match (parse_semver_major_minor(ta), parse_semver_major_minor(tb)) {
        (Some((maj_a, min_a)), Some((maj_b, min_b))) => {
            if maj_a != maj_b {
                false
            } else if maj_a == 0 {
                min_a == min_b
            } else {
                true
            }
        }
        _ => false,
    }
}

/// Validates that no shared dependency in a workspace diamond graph pins
/// incompatible versions, conflicting checksums, or conflicting local paths,
/// rejecting violations fail-closed with `E-PKG-DIAMOND-CONFLICT`.
pub fn validate_diamond_dependencies(pins: &[PackageDepPin]) -> Result<(), String> {
    let mut by_dep: BTreeMap<&str, Vec<&PackageDepPin>> = BTreeMap::new();
    for pin in pins {
        by_dep.entry(pin.dep_name.as_str()).or_default().push(pin);
    }

    for (dep_name, dep_pins) in by_dep {
        for i in 0..dep_pins.len() {
            for j in (i + 1)..dep_pins.len() {
                let left = dep_pins[i];
                let right = dep_pins[j];

                if let (Some(v1), Some(v2)) = (&left.version, &right.version)
                    && !versions_are_diamond_compatible(v1, v2)
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting versions for dependency '{dep_name}': '{}' requires '{v1}' while '{}' requires '{v2}'",
                        left.requester, right.requester
                    ));
                }

                if let (Some(c1), Some(c2)) = (&left.checksum, &right.checksum)
                    && !c1.trim().is_empty()
                    && !c2.trim().is_empty()
                    && c1.trim() != c2.trim()
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting checksums for dependency '{dep_name}': '{}' pins '{c1}' while '{}' pins '{c2}'",
                        left.requester, right.requester
                    ));
                }

                if let (Some(p1), Some(p2)) = (&left.path, &right.path)
                    && !p1.trim().is_empty()
                    && !p2.trim().is_empty()
                    && p1.trim() != p2.trim()
                {
                    return Err(format!(
                        "E-PKG-DIAMOND-CONFLICT: conflicting paths for dependency '{dep_name}': '{}' uses '{p1}' while '{}' uses '{p2}'",
                        left.requester, right.requester
                    ));
                }
            }
        }
    }

    Ok(())
}
