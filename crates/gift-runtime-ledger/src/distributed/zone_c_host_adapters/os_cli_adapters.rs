//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Zone C live OS/CLI host adapters with strict capability containment and DST parity:
//! - [`StdConsoleHostAdapter`]: live or capturable stdout/stderr writer with a 64 KiB line guard.
//! - [`SandboxedFsHostAdapter`]: canonical-root filesystem adapter rejecting path traversal.
//! - [`ScopedEnvHostAdapter`]: explicit `BTreeSet<String>` key allowlist with zero ambient env leakage.
//! - [`DeterministicSeedEntropyAdapter`]: SplitMix64 seeded entropy source for bit-exact DST parity.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Component, Path, PathBuf};

/// Maximum permitted byte length of a single console output line (64 KiB).
pub const MAX_CONSOLE_LINE_BYTES: usize = 1 << 16;

// ============================================================================
// 1. Bounded Console Host Adapter (`std.console`)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConsoleMode {
    Live,
    Capturing,
}

/// Zone C console host adapter supporting either live stdio emission or deterministic
/// in-memory capture, enforcing a hard per-line byte ceiling (`MAX_CONSOLE_LINE_BYTES`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StdConsoleHostAdapter {
    mode: ConsoleMode,
    max_line_bytes: usize,
    stdout_lines: Vec<String>,
    stderr_lines: Vec<String>,
}

impl StdConsoleHostAdapter {
    /// Constructs a live adapter writing lines directly to process stdout and stderr.
    pub const fn live() -> Self {
        Self {
            mode: ConsoleMode::Live,
            max_line_bytes: MAX_CONSOLE_LINE_BYTES,
            stdout_lines: Vec::new(),
            stderr_lines: Vec::new(),
        }
    }

    /// Constructs a capturable adapter storing lines deterministically in memory.
    pub const fn capturing() -> Self {
        Self {
            mode: ConsoleMode::Capturing,
            max_line_bytes: MAX_CONSOLE_LINE_BYTES,
            stdout_lines: Vec::new(),
            stderr_lines: Vec::new(),
        }
    }

    /// Overrides the maximum permitted line length (clamped to `1..=MAX_CONSOLE_LINE_BYTES`).
    pub const fn with_max_line_bytes(mut self, limit: usize) -> Self {
        if limit == 0 {
            self.max_line_bytes = 1;
        } else if limit > MAX_CONSOLE_LINE_BYTES {
            self.max_line_bytes = MAX_CONSOLE_LINE_BYTES;
        } else {
            self.max_line_bytes = limit;
        }
        self
    }

    /// Returns the active per-line byte guard ceiling.
    pub const fn max_line_bytes(&self) -> usize {
        self.max_line_bytes
    }

    /// Writes one line to stdout after enforcing the bounded line guard.
    pub fn write_line(&mut self, line: &str) -> Result<(), String> {
        self.check_line_bound(line)?;
        match self.mode {
            ConsoleMode::Live => {
                let stdout = io::stdout();
                let mut handle = stdout.lock();
                writeln!(handle, "{line}")
                    .map_err(|err| format!("console stdout write failed: {err}"))
            }
            ConsoleMode::Capturing => {
                self.stdout_lines.push(line.to_string());
                Ok(())
            }
        }
    }

    /// Writes one line to stderr after enforcing the bounded line guard.
    pub fn write_err(&mut self, line: &str) -> Result<(), String> {
        self.check_line_bound(line)?;
        match self.mode {
            ConsoleMode::Live => {
                let stderr = io::stderr();
                let mut handle = stderr.lock();
                writeln!(handle, "{line}")
                    .map_err(|err| format!("console stderr write failed: {err}"))
            }
            ConsoleMode::Capturing => {
                self.stderr_lines.push(line.to_string());
                Ok(())
            }
        }
    }

    /// Returns captured stdout lines (empty in live mode).
    pub fn stdout_lines(&self) -> &[String] {
        &self.stdout_lines
    }

    /// Returns captured stderr lines (empty in live mode).
    pub fn stderr_lines(&self) -> &[String] {
        &self.stderr_lines
    }

    fn check_line_bound(&self, line: &str) -> Result<(), String> {
        if line.len() > self.max_line_bytes {
            return Err(format!(
                "console line length {} exceeds bounded limit {} bytes",
                line.len(),
                self.max_line_bytes
            ));
        }
        Ok(())
    }
}

// ============================================================================
// 2. Canonical-Root Sandboxed Filesystem Host Adapter (`std.fs`)
// ============================================================================

/// Zone C filesystem host adapter strictly confined to a canonical root directory.
/// Rejects absolute paths, NUL bytes, `..` parent traversal, and symlink escapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxedFsHostAdapter {
    root: PathBuf,
}

impl SandboxedFsHostAdapter {
    /// Creates a sandboxed adapter rooted at an existing directory (canonicalized eagerly).
    pub fn new(root: impl AsRef<Path>) -> Result<Self, String> {
        let canonical = fs::canonicalize(root.as_ref())
            .map_err(|err| format!("failed to canonicalize sandbox root: {err}"))?;
        if !canonical.is_dir() {
            return Err("sandbox root must be an existing directory".to_string());
        }
        Ok(Self { root: canonical })
    }

    /// Returns the canonical root directory of this sandbox.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves `rel_path` strictly inside `self.root`, rejecting traversal or escape attempts.
    fn resolve_contained(&self, rel_path: &str, must_exist: bool) -> Result<PathBuf, String> {
        if rel_path.is_empty() {
            return Err("sandbox path must be non-empty".to_string());
        }
        if rel_path.bytes().any(|b| b == 0) {
            return Err("sandbox path must not contain NUL bytes".to_string());
        }
        let candidate_rel = Path::new(rel_path);
        if candidate_rel.is_absolute() {
            return Err(format!(
                "absolute path `{rel_path}` is forbidden in sandbox"
            ));
        }

        let mut normalized = self.root.clone();
        let mut saw_normal = false;
        for comp in candidate_rel.components() {
            match comp {
                Component::Normal(seg) => {
                    normalized.push(seg);
                    saw_normal = true;
                }
                Component::CurDir => {}
                Component::ParentDir => {
                    return Err(format!(
                        "parent directory traversal `..` in `{rel_path}` is forbidden in sandbox"
                    ));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(format!(
                        "rooted path prefix in `{rel_path}` is forbidden in sandbox"
                    ));
                }
            }
        }
        if !saw_normal {
            return Err(format!(
                "sandbox path `{rel_path}` must reference a file inside root"
            ));
        }

        if normalized.exists() {
            let canon = fs::canonicalize(&normalized)
                .map_err(|err| format!("failed to canonicalize target `{rel_path}`: {err}"))?;
            if !canon.starts_with(&self.root) {
                return Err(format!(
                    "resolved path for `{rel_path}` escapes sandbox root"
                ));
            }
            return Ok(canon);
        }

        if must_exist {
            return Err(format!("sandbox path `{rel_path}` does not exist"));
        }

        // Verify the nearest existing ancestor remains strictly inside `self.root`.
        let mut ancestor = normalized.parent();
        while let Some(dir) = ancestor {
            if dir.exists() {
                let canon_dir = fs::canonicalize(dir)
                    .map_err(|err| format!("failed to canonicalize ancestor directory: {err}"))?;
                if !canon_dir.starts_with(&self.root) {
                    return Err(format!(
                        "ancestor directory for `{rel_path}` escapes sandbox root"
                    ));
                }
                break;
            }
            ancestor = dir.parent();
        }
        Ok(normalized)
    }

    /// Returns `true` iff the contained relative path exists inside the sandbox root.
    pub fn exists(&self, rel_path: &str) -> Result<bool, String> {
        let resolved = self.resolve_contained(rel_path, false)?;
        Ok(resolved.exists())
    }

    /// Reads a UTF-8 text file strictly inside the sandbox root.
    pub fn read_text(&self, rel_path: &str) -> Result<String, String> {
        let resolved = self.resolve_contained(rel_path, true)?;
        fs::read_to_string(&resolved)
            .map_err(|err| format!("sandbox read_text `{rel_path}` failed: {err}"))
    }

    /// Writes a UTF-8 text file strictly inside the sandbox root (creating safe subdirectories).
    pub fn write_text(&self, rel_path: &str, content: &str) -> Result<(), String> {
        let resolved = self.resolve_contained(rel_path, false)?;
        if let Some(parent) = resolved.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("sandbox create_dir_all for `{rel_path}` failed: {err}"))?;
            let canon_parent = fs::canonicalize(parent)
                .map_err(|err| format!("failed to canonicalize parent for `{rel_path}`: {err}"))?;
            if !canon_parent.starts_with(&self.root) {
                return Err(format!(
                    "parent directory for `{rel_path}` escapes sandbox root"
                ));
            }
        }
        fs::write(&resolved, content.as_bytes())
            .map_err(|err| format!("sandbox write_text `{rel_path}` failed: {err}"))
    }
}

// ============================================================================
// 3. Scoped Allowlist Environment Host Adapter (`std.env`)
// ============================================================================

/// Zone C environment adapter enforcing an explicit `BTreeSet<String>` key allowlist.
/// Keys outside the allowlist always resolve to `None` with zero ambient environment leakage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedEnvHostAdapter {
    allowed_keys: BTreeSet<String>,
    overrides: Option<BTreeMap<String, String>>,
}

impl ScopedEnvHostAdapter {
    /// Constructs a live adapter that may query `std::env::var` ONLY for keys in `allowed_keys`.
    pub fn live(allowed_keys: BTreeSet<String>) -> Self {
        Self {
            allowed_keys,
            overrides: None,
        }
    }

    /// Constructs a deterministic in-memory adapter backed by `values` and filtered by `allowed_keys`.
    pub fn from_map(allowed_keys: BTreeSet<String>, values: BTreeMap<String, String>) -> Self {
        Self {
            allowed_keys,
            overrides: Some(values),
        }
    }

    /// Returns the explicit allowlist of readable environment variable names.
    pub fn allowed_keys(&self) -> &BTreeSet<String> {
        &self.allowed_keys
    }

    /// Looks up `key` iff it is explicitly allowlisted; returns `None` for any disallowed key.
    pub fn get(&self, key: &str) -> Option<String> {
        if !self.allowed_keys.contains(key) {
            return None;
        }
        match &self.overrides {
            Some(map) => map.get(key).cloned(),
            None => std::env::var(key).ok(),
        }
    }
}

// ============================================================================
// 4. Deterministic SplitMix64 Seeded Entropy Adapter (`std.rand` DST Parity)
// ============================================================================

/// Deterministic SplitMix64 entropy adapter guaranteeing bit-exact replay across DST runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeterministicSeedEntropyAdapter {
    state: u64,
}

impl DeterministicSeedEntropyAdapter {
    /// Initializes a deterministic SplitMix64 stream from `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the current internal SplitMix64 state word.
    pub const fn state(&self) -> u64 {
        self.state
    }

    /// Advances SplitMix64 by one step and returns the next pseudorandom `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Fills `dest` deterministically with SplitMix64 little-endian output bytes.
    pub fn fill_bytes(&mut self, dest: &mut [u8]) {
        for chunk in dest.chunks_mut(8) {
            let word = self.next_u64().to_le_bytes();
            for (slot, byte) in chunk.iter_mut().zip(word) {
                *slot = byte;
            }
        }
    }

    /// Generates a fixed-size deterministic byte array `[u8; N]`.
    pub fn next_bytes<const N: usize>(&mut self) -> [u8; N] {
        let mut buf = [0u8; N];
        self.fill_bytes(&mut buf);
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_adapter_captures_lines_and_enforces_64kib_bound() {
        let mut console = StdConsoleHostAdapter::capturing();
        assert_eq!(console.max_line_bytes(), MAX_CONSOLE_LINE_BYTES);
        assert_eq!(console.write_line("hello gift"), Ok(()));
        assert_eq!(console.write_err("warn: check"), Ok(()));
        assert_eq!(console.stdout_lines(), &["hello gift".to_string()]);
        assert_eq!(console.stderr_lines(), &["warn: check".to_string()]);

        let exact_max = "a".repeat(MAX_CONSOLE_LINE_BYTES);
        assert_eq!(console.write_line(&exact_max), Ok(()));

        let too_long = "b".repeat(MAX_CONSOLE_LINE_BYTES + 1);
        assert!(console.write_line(&too_long).is_err());
        assert!(console.write_err(&too_long).is_err());
    }

    #[test]
    fn sandboxed_fs_adapter_reads_writes_and_rejects_traversal() {
        let mut rng = DeterministicSeedEntropyAdapter::new(0x5A17_0001);
        let suffix = rng.next_u64();
        let root_dir = std::env::temp_dir().join(format!("gift_sandbox_fs_test_{suffix:016x}"));
        fs::create_dir_all(&root_dir).expect("create temp sandbox dir");

        let adapter = SandboxedFsHostAdapter::new(&root_dir).expect("init sandbox");
        assert_eq!(adapter.exists("nested/data.txt"), Ok(false));
        assert_eq!(
            adapter.write_text("nested/data.txt", "deterministic payload"),
            Ok(())
        );
        assert_eq!(adapter.exists("nested/data.txt"), Ok(true));
        assert_eq!(
            adapter.read_text("nested/data.txt"),
            Ok("deterministic payload".to_string())
        );

        // Strict path-traversal and absolute-path rejections
        assert!(adapter.read_text("../outside.txt").is_err());
        assert!(adapter.write_text("nested/../../escape.txt", "x").is_err());
        assert!(adapter.exists("/etc/passwd").is_err());
        assert!(adapter.read_text("").is_err());
        assert!(adapter.write_text("bad\0name.txt", "x").is_err());

        let _ = fs::remove_dir_all(&root_dir);
    }

    #[test]
    fn scoped_env_adapter_enforces_allowlist_isolation() {
        let mut allowed = BTreeSet::new();
        allowed.insert("GIFT_MODE".to_string());
        allowed.insert("GIFT_REGION".to_string());

        let mut env_values = BTreeMap::new();
        env_values.insert("GIFT_MODE".to_string(), "zone_b".to_string());
        env_values.insert("SECRET_API_KEY".to_string(), "leaked".to_string());

        let adapter = ScopedEnvHostAdapter::from_map(allowed, env_values);
        assert_eq!(adapter.get("GIFT_MODE"), Some("zone_b".to_string()));
        assert_eq!(adapter.get("GIFT_REGION"), None);
        assert_eq!(adapter.get("SECRET_API_KEY"), None);

        // Live adapter also returns None for non-allowlisted ambient vars like PATH
        let live_empty = ScopedEnvHostAdapter::live(BTreeSet::new());
        assert_eq!(live_empty.get("PATH"), None);
    }

    #[test]
    fn deterministic_seed_entropy_adapter_splitmix64_dst_parity() {
        let mut a = DeterministicSeedEntropyAdapter::new(42);
        let mut b = DeterministicSeedEntropyAdapter::new(42);
        let mut c = DeterministicSeedEntropyAdapter::new(43);

        let bytes_a: [u8; 24] = a.next_bytes();
        let bytes_b: [u8; 24] = b.next_bytes();
        let bytes_c: [u8; 24] = c.next_bytes();

        assert_eq!(bytes_a, bytes_b);
        assert_eq!(a.state(), b.state());
        assert_ne!(bytes_a, bytes_c);
    }
}
