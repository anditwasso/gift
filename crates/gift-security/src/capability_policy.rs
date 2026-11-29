// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M3)
//!
//! Deno-style fail-closed runtime capability policy (`HostCapabilityPolicy`) for
//! `giftc run` and Zone C host adapter gates (`Read`, `Write`, `Net`, `Env`, `Db`,
//! `Run`, `Clock`, `Entropy`).
//!
//! Hard invariants:
//! - Default posture is strictly deny-all (`HostCapabilityPolicy::deny_all()`).
//! - Deterministic ordered `BTreeSet` allowlists only.
//! - Path traversal (`..`, NUL bytes, percent-encoded traversal) is rejected on
//!   both `check_read` and `check_write`, even under `CapabilityScope::AllowAll`.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

/// Canonical diagnostic code emitted when a runtime host capability check fails.
pub const ERR_E_SEC_CAPABILITY_DENIED: &str = "E-SEC-CAPABILITY-DENIED";

/// Canonical diagnostic code emitted when a CLI `--allow-*` capability flag is malformed or unknown.
pub const ERR_E_SEC_INVALID_CAPABILITY_FLAG: &str = "E-SEC-INVALID-CAPABILITY-FLAG";

/// Capability family governed by [`HostCapabilityPolicy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CapabilityKind {
    Read,
    Write,
    Net,
    Env,
    Db,
    Run,
    Clock,
    Entropy,
}

impl CapabilityKind {
    /// Canonical lowercase name of this capability family.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Net => "net",
            Self::Env => "env",
            Self::Db => "db",
            Self::Run => "run",
            Self::Clock => "clock",
            Self::Entropy => "entropy",
        }
    }
}

/// Structured fail-closed error returned by [`HostCapabilityPolicy`] checks and CLI flag parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityError {
    pub code: &'static str,
    pub capability: CapabilityKind,
    pub target: String,
    pub reason: String,
}

impl CapabilityError {
    #[must_use]
    fn denied(capability: CapabilityKind, target: &str, reason: impl Into<String>) -> Self {
        Self {
            code: ERR_E_SEC_CAPABILITY_DENIED,
            capability,
            target: target.to_string(),
            reason: reason.into(),
        }
    }

    #[must_use]
    fn invalid_flag(capability: CapabilityKind, flag: &str, reason: impl Into<String>) -> Self {
        Self {
            code: ERR_E_SEC_INVALID_CAPABILITY_FLAG,
            capability,
            target: flag.to_string(),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for CapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] capability `{}` rejected for `{}`: {}",
            self.code,
            self.capability.as_str(),
            self.target,
            self.reason
        )
    }
}

impl Error for CapabilityError {}

/// Access scope for a single parameterized host capability.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CapabilityScope {
    /// Capability is completely denied (default fail-closed posture).
    #[default]
    Denied,
    /// Capability is permitted only for targets matching this deterministic allowlist.
    AllowList(BTreeSet<String>),
    /// Capability is permitted for all syntactically safe targets.
    AllowAll,
}

impl CapabilityScope {
    /// Monotonically widens `self` with `other` (`Denied < AllowList < AllowAll`).
    pub fn merge(&mut self, other: Self) {
        match (&mut *self, other) {
            (Self::AllowAll, _) | (_, Self::Denied) => {}
            (_, Self::AllowAll) => {
                *self = Self::AllowAll;
            }
            (Self::Denied, Self::AllowList(set)) => {
                *self = Self::AllowList(set);
            }
            (Self::AllowList(existing), Self::AllowList(incoming)) => {
                for item in incoming {
                    existing.insert(item);
                }
            }
        }
    }

    /// Returns `true` when this capability scope is completely denied.
    #[must_use]
    pub const fn is_denied(&self) -> bool {
        matches!(self, Self::Denied)
    }
}

/// Deno-style runtime host capability policy enforced by `giftc run` and Zone C host adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCapabilityPolicy {
    pub read: CapabilityScope,
    pub write: CapabilityScope,
    pub net: CapabilityScope,
    pub env: CapabilityScope,
    pub db: CapabilityScope,
    pub run: CapabilityScope,
    pub clock: bool,
    pub entropy: bool,
}

impl Default for HostCapabilityPolicy {
    fn default() -> Self {
        Self::deny_all()
    }
}

impl HostCapabilityPolicy {
    /// Returns the default fail-closed policy denying all host capabilities.
    #[must_use]
    pub const fn deny_all() -> Self {
        Self {
            read: CapabilityScope::Denied,
            write: CapabilityScope::Denied,
            net: CapabilityScope::Denied,
            env: CapabilityScope::Denied,
            db: CapabilityScope::Denied,
            run: CapabilityScope::Denied,
            clock: false,
            entropy: false,
        }
    }

    /// Returns a fully permissive policy allowing all host capabilities
    /// (path-traversal and malformed-target guards remain active).
    #[must_use]
    pub const fn allow_all() -> Self {
        Self {
            read: CapabilityScope::AllowAll,
            write: CapabilityScope::AllowAll,
            net: CapabilityScope::AllowAll,
            env: CapabilityScope::AllowAll,
            db: CapabilityScope::AllowAll,
            run: CapabilityScope::AllowAll,
            clock: true,
            entropy: true,
        }
    }

    /// Parses Deno-style CLI capability flags into a deterministic [`HostCapabilityPolicy`].
    ///
    /// Supported flags:
    /// - `--allow-read[=a,b]`
    /// - `--allow-write[=a,b]`
    /// - `--allow-net[=h1,h2]`
    /// - `--allow-env[=k1,k2]`
    /// - `--allow-db[=d]`
    /// - `--allow-run[=b]`
    /// - `--allow-clock`
    /// - `--allow-entropy`
    /// - `--allow-all`
    pub fn from_cli_flags(flags: &[String]) -> Result<Self, CapabilityError> {
        let mut policy = Self::deny_all();
        for raw_flag in flags {
            let flag = raw_flag.trim();
            if flag == "--allow-all" {
                policy = Self::allow_all();
                continue;
            }
            if flag == "--allow-clock" {
                policy.clock = true;
                continue;
            }
            if flag == "--allow-entropy" {
                policy.entropy = true;
                continue;
            }
            if let Some(scope) =
                parse_scoped_flag(flag, "--allow-read", CapabilityKind::Read, true)?
            {
                policy.read.merge(scope);
                continue;
            }
            if let Some(scope) =
                parse_scoped_flag(flag, "--allow-write", CapabilityKind::Write, true)?
            {
                policy.write.merge(scope);
                continue;
            }
            if let Some(scope) = parse_scoped_flag(flag, "--allow-net", CapabilityKind::Net, false)?
            {
                policy.net.merge(scope);
                continue;
            }
            if let Some(scope) = parse_scoped_flag(flag, "--allow-env", CapabilityKind::Env, false)?
            {
                policy.env.merge(scope);
                continue;
            }
            if let Some(scope) = parse_scoped_flag(flag, "--allow-db", CapabilityKind::Db, false)? {
                policy.db.merge(scope);
                continue;
            }
            if let Some(scope) = parse_scoped_flag(flag, "--allow-run", CapabilityKind::Run, false)?
            {
                policy.run.merge(scope);
                continue;
            }
            return Err(CapabilityError::invalid_flag(
                CapabilityKind::Run,
                flag,
                "unrecognized capability flag",
            ));
        }
        Ok(policy)
    }

    /// Checks whether reading `path` is permitted under this policy.
    ///
    /// Always rejects empty paths and path traversal (`..`, NUL, percent-encoded traversal).
    pub fn check_read(&self, path: &str) -> Result<(), CapabilityError> {
        check_fs_path(&self.read, CapabilityKind::Read, path)
    }

    /// Checks whether writing `path` is permitted under this policy.
    ///
    /// Always rejects empty paths and path traversal (`..`, NUL, percent-encoded traversal).
    pub fn check_write(&self, path: &str) -> Result<(), CapabilityError> {
        check_fs_path(&self.write, CapabilityKind::Write, path)
    }

    /// Checks whether outbound/inbound network access to `host` is permitted.
    pub fn check_net(&self, host: &str) -> Result<(), CapabilityError> {
        let trimmed = host.trim();
        if trimmed.is_empty() || trimmed.bytes().any(|b| b == 0 || b.is_ascii_whitespace()) {
            return Err(CapabilityError::denied(
                CapabilityKind::Net,
                host,
                "invalid or empty network host",
            ));
        }
        match &self.net {
            CapabilityScope::Denied => Err(CapabilityError::denied(
                CapabilityKind::Net,
                trimmed,
                "network access is denied (pass --allow-net)",
            )),
            CapabilityScope::AllowAll => Ok(()),
            CapabilityScope::AllowList(allowed) => {
                if allowed
                    .iter()
                    .any(|entry| host_matches_allow_entry(trimmed, entry))
                {
                    Ok(())
                } else {
                    Err(CapabilityError::denied(
                        CapabilityKind::Net,
                        trimmed,
                        "host is not in --allow-net allowlist",
                    ))
                }
            }
        }
    }

    /// Checks whether reading environment variable `key` is permitted.
    pub fn check_env(&self, key: &str) -> Result<(), CapabilityError> {
        if key.is_empty() || key.contains('\0') || key.contains('=') {
            return Err(CapabilityError::denied(
                CapabilityKind::Env,
                key,
                "invalid environment variable key",
            ));
        }
        match &self.env {
            CapabilityScope::Denied => Err(CapabilityError::denied(
                CapabilityKind::Env,
                key,
                "environment access is denied (pass --allow-env)",
            )),
            CapabilityScope::AllowAll => Ok(()),
            CapabilityScope::AllowList(allowed) => {
                if allowed.contains(key) {
                    Ok(())
                } else {
                    Err(CapabilityError::denied(
                        CapabilityKind::Env,
                        key,
                        "key is not in --allow-env allowlist",
                    ))
                }
            }
        }
    }

    /// Checks whether database access for `dsn_key` is permitted.
    pub fn check_db(&self, dsn_key: &str) -> Result<(), CapabilityError> {
        let trimmed = dsn_key.trim();
        if trimmed.is_empty() || trimmed.contains('\0') {
            return Err(CapabilityError::denied(
                CapabilityKind::Db,
                dsn_key,
                "invalid or empty database DSN key",
            ));
        }
        match &self.db {
            CapabilityScope::Denied => Err(CapabilityError::denied(
                CapabilityKind::Db,
                trimmed,
                "database access is denied (pass --allow-db)",
            )),
            CapabilityScope::AllowAll => Ok(()),
            CapabilityScope::AllowList(allowed) => {
                if allowed.contains(trimmed) {
                    Ok(())
                } else {
                    Err(CapabilityError::denied(
                        CapabilityKind::Db,
                        trimmed,
                        "database key is not in --allow-db allowlist",
                    ))
                }
            }
        }
    }

    /// Checks whether spawning external binary `bin` is permitted.
    pub fn check_run(&self, bin: &str) -> Result<(), CapabilityError> {
        let trimmed = bin.trim();
        if trimmed.is_empty()
            || path_has_traversal(trimmed)
            || trimmed
                .bytes()
                .any(|b| b.is_ascii_whitespace() || matches!(b, b';' | b'|' | b'&' | b'`' | b'$'))
        {
            return Err(CapabilityError::denied(
                CapabilityKind::Run,
                bin,
                "invalid binary name or forbidden shell metacharacter",
            ));
        }
        match &self.run {
            CapabilityScope::Denied => Err(CapabilityError::denied(
                CapabilityKind::Run,
                trimmed,
                "subprocess execution is denied (pass --allow-run)",
            )),
            CapabilityScope::AllowAll => Ok(()),
            CapabilityScope::AllowList(allowed) => {
                if allowed.contains(trimmed) {
                    Ok(())
                } else {
                    Err(CapabilityError::denied(
                        CapabilityKind::Run,
                        trimmed,
                        "binary is not in --allow-run allowlist",
                    ))
                }
            }
        }
    }

    /// Checks whether host wall/monotonic clock access is permitted.
    pub fn check_clock(&self) -> Result<(), CapabilityError> {
        if self.clock {
            Ok(())
        } else {
            Err(CapabilityError::denied(
                CapabilityKind::Clock,
                "MonotonicClock",
                "host clock access is denied (pass --allow-clock)",
            ))
        }
    }

    /// Checks whether host CSPRNG entropy access is permitted.
    pub fn check_entropy(&self) -> Result<(), CapabilityError> {
        if self.entropy {
            Ok(())
        } else {
            Err(CapabilityError::denied(
                CapabilityKind::Entropy,
                "Entropy",
                "host entropy access is denied (pass --allow-entropy)",
            ))
        }
    }
}

fn parse_scoped_flag(
    flag: &str,
    prefix: &str,
    kind: CapabilityKind,
    validate_fs_entries: bool,
) -> Result<Option<CapabilityScope>, CapabilityError> {
    if flag == prefix {
        return Ok(Some(CapabilityScope::AllowAll));
    }
    let Some(rest) = flag.strip_prefix(prefix) else {
        return Ok(None);
    };
    let Some(csv) = rest.strip_prefix('=') else {
        return Ok(None);
    };
    if csv.is_empty() {
        return Err(CapabilityError::invalid_flag(
            kind,
            flag,
            "empty allowlist after `=`",
        ));
    }
    let mut entries = BTreeSet::new();
    for raw_item in csv.split(',') {
        let item = raw_item.trim();
        if item.is_empty() {
            return Err(CapabilityError::invalid_flag(
                kind,
                flag,
                "empty item in comma-separated allowlist",
            ));
        }
        if validate_fs_entries && path_has_traversal(item) {
            return Err(CapabilityError::invalid_flag(
                kind,
                flag,
                "path traversal component is forbidden in filesystem allowlist",
            ));
        }
        entries.insert(item.to_string());
    }
    Ok(Some(CapabilityScope::AllowList(entries)))
}

fn check_fs_path(
    scope: &CapabilityScope,
    kind: CapabilityKind,
    path: &str,
) -> Result<(), CapabilityError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CapabilityError::denied(
            kind,
            path,
            "empty filesystem path is forbidden",
        ));
    }
    if path_has_traversal(trimmed) {
        return Err(CapabilityError::denied(
            kind,
            trimmed,
            "path traversal component (`..`, NUL, or encoded separator) is forbidden",
        ));
    }
    match scope {
        CapabilityScope::Denied => Err(CapabilityError::denied(
            kind,
            trimmed,
            format!(
                "filesystem {} access is denied (pass --allow-{})",
                kind.as_str(),
                kind.as_str()
            ),
        )),
        CapabilityScope::AllowAll => Ok(()),
        CapabilityScope::AllowList(allowed) => {
            if allowed
                .iter()
                .any(|entry| path_matches_allow_entry(trimmed, entry))
            {
                Ok(())
            } else {
                Err(CapabilityError::denied(
                    kind,
                    trimmed,
                    format!("path is outside --allow-{} allowlist", kind.as_str()),
                ))
            }
        }
    }
}

fn path_has_traversal(path: &str) -> bool {
    let bytes = path.as_bytes();
    if bytes.contains(&0) {
        return true;
    }
    for window in bytes.windows(3) {
        if let [b'%', h1, h2] = window {
            let lo1 = h1.to_ascii_lowercase();
            let lo2 = h2.to_ascii_lowercase();
            if matches!(
                (lo1, lo2),
                (b'0', b'0') | (b'2', b'e') | (b'2', b'f') | (b'5', b'c')
            ) {
                return true;
            }
        }
    }
    path.split(['/', '\\']).any(|segment| segment == "..")
}

fn normalize_fs_path(path: &str) -> String {
    let unified = path.replace('\\', "/");
    let stripped = unified.trim_end_matches('/');
    if stripped.is_empty() && unified.starts_with('/') {
        "/".to_string()
    } else {
        stripped.to_string()
    }
}

fn path_matches_allow_entry(path: &str, allowed: &str) -> bool {
    let norm_path = normalize_fs_path(path);
    let norm_allowed = normalize_fs_path(allowed);
    if norm_allowed == "/" {
        return norm_path.starts_with('/');
    }
    if norm_path == norm_allowed {
        return true;
    }
    match norm_path.strip_prefix(&norm_allowed) {
        Some(rest) => rest.starts_with('/'),
        None => false,
    }
}

fn host_matches_allow_entry(host: &str, allowed: &str) -> bool {
    if host.eq_ignore_ascii_case(allowed) {
        return true;
    }
    if let Some(suffix) = allowed.strip_prefix("*.") {
        let lower_host = host.to_ascii_lowercase();
        let lower_suffix = suffix.to_ascii_lowercase();
        if let Some(prefix) = lower_host.strip_suffix(&lower_suffix) {
            return prefix.ends_with('.') && prefix.len() > 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_all_is_default_and_blocks_every_capability() {
        let policy = HostCapabilityPolicy::default();
        assert_eq!(policy, HostCapabilityPolicy::deny_all());

        assert_eq!(
            policy.check_read("data/input.json").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_write("out/report.txt").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_net("api.example.com").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_env("HOME").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_db("PRIMARY_DB").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_run("git").err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_clock().err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
        assert_eq!(
            policy.check_entropy().err().map(|e| e.code),
            Some(ERR_E_SEC_CAPABILITY_DENIED)
        );
    }

    #[test]
    fn allow_all_permits_capabilities_but_still_rejects_path_traversal() {
        let policy = HostCapabilityPolicy::allow_all();
        assert!(
            policy
                .check_read("examples/basics/00_hello_console.gift")
                .is_ok()
        );
        assert!(policy.check_write("target/out.json").is_ok());
        assert!(policy.check_net("127.0.0.1:8080").is_ok());
        assert!(policy.check_env("GIFT_ENV").is_ok());
        assert!(policy.check_db("LEDGER_DB").is_ok());
        assert!(policy.check_run("sqlite3").is_ok());
        assert!(policy.check_clock().is_ok());
        assert!(policy.check_entropy().is_ok());

        for evil in [
            "../etc/passwd",
            "data/../../secret.key",
            "data/%2e%2e/secret.key",
            "data/file\0.txt",
            "",
        ] {
            assert_eq!(
                policy.check_read(evil).err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert_eq!(
                policy.check_write(evil).err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
        }
    }

    #[test]
    fn scoped_allowlists_enforce_exact_and_prefix_boundaries() {
        let flags = vec![
            "--allow-read=examples,data/config.json".to_string(),
            "--allow-write=out/artifacts".to_string(),
            "--allow-net=api.gift.dev,*.internal.local".to_string(),
            "--allow-env=GIFT_MODE,TZ".to_string(),
            "--allow-db=LEDGER_DSN".to_string(),
            "--allow-run=jq".to_string(),
            "--allow-clock".to_string(),
        ];
        let parsed = HostCapabilityPolicy::from_cli_flags(&flags);
        assert!(parsed.is_ok());
        if let Ok(policy) = parsed {
            assert!(
                policy
                    .check_read("examples/basics/00_hello_console.gift")
                    .is_ok()
            );
            assert!(policy.check_read("data/config.json").is_ok());
            assert_eq!(
                policy
                    .check_read("examples_other/foo.gift")
                    .err()
                    .map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_write("out/artifacts/result.json").is_ok());
            assert_eq!(
                policy.check_write("out/other.json").err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_net("api.gift.dev").is_ok());
            assert!(policy.check_net("db.internal.local").is_ok());
            assert_eq!(
                policy.check_net("evil.com").err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_env("GIFT_MODE").is_ok());
            assert_eq!(
                policy.check_env("SECRET_KEY").err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_db("LEDGER_DSN").is_ok());
            assert_eq!(
                policy.check_db("OTHER_DSN").err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_run("jq").is_ok());
            assert_eq!(
                policy.check_run("jq;rm -rf /").err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
            assert!(policy.check_clock().is_ok());
            assert_eq!(
                policy.check_entropy().err().map(|e| e.code),
                Some(ERR_E_SEC_CAPABILITY_DENIED)
            );
        }
    }

    #[test]
    fn from_cli_flags_merges_repeats_and_handles_allow_all() {
        let merged = HostCapabilityPolicy::from_cli_flags(&[
            "--allow-read=a".to_string(),
            "--allow-read=b".to_string(),
            "--allow-entropy".to_string(),
        ]);
        assert!(merged.is_ok());
        if let Ok(policy) = merged {
            assert!(policy.check_read("a/file.txt").is_ok());
            assert!(policy.check_read("b/file.txt").is_ok());
            assert!(policy.check_read("c/file.txt").is_err());
            assert!(policy.check_entropy().is_ok());
        }

        let all = HostCapabilityPolicy::from_cli_flags(&["--allow-all".to_string()]);
        assert_eq!(all, Ok(HostCapabilityPolicy::allow_all()));
    }

    #[test]
    fn from_cli_flags_rejects_unknown_and_malformed_flags() {
        for bad in [
            "--allow-read=",
            "--allow-read=a,,b",
            "--allow-write=../escape",
            "--allow-magic",
        ] {
            let res = HostCapabilityPolicy::from_cli_flags(&[bad.to_string()]);
            assert_eq!(
                res.err().map(|e| e.code),
                Some(ERR_E_SEC_INVALID_CAPABILITY_FLAG)
            );
        }
    }
}
