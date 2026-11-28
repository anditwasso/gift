// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Production operations, secret redaction, graceful shutdown coordination,
//! and deterministic reproducible build attestation for Gift v1.0.

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};
use std::hint::black_box;
use std::sync::atomic::{Ordering, compiler_fence};

/// Opaque wrapper for sensitive string material that never leaks through
/// `Debug` or `Display` formatting and zeroes its backing buffer on drop.
pub struct SecretString {
    inner: String,
}

impl SecretString {
    /// Creates a new `SecretString` wrapping the provided sensitive value.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            inner: value.into(),
        }
    }

    /// Explicitly exposes the underlying secret slice for vetted sink use.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.inner
    }

    /// Returns the byte length of the wrapped secret without exposing bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns `true` if the wrapped secret is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Constant-time equality comparison over the wrapped secret bytes.
    #[must_use]
    pub fn ct_eq(&self, other: &Self) -> bool {
        let a = self.inner.as_bytes();
        let b = other.inner.as_bytes();
        let max_len = a.len().max(b.len());
        let mut diff: u8 = if a.len() == b.len() { 0 } else { 1 };
        for idx in 0..max_len {
            let ba = if idx < a.len() { a[idx] } else { 0 };
            let bb = if idx < b.len() { b[idx] } else { 0 };
            diff |= ba ^ bb;
        }
        black_box(diff) == 0
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        let mut bytes = std::mem::take(&mut self.inner).into_bytes();
        bytes.fill(0);
        black_box(&bytes);
        compiler_fence(Ordering::SeqCst);
        bytes.clear();
    }
}

/// POSIX termination signals handled by `ShutdownCoordinator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownSignal {
    SigTerm,
    SigInt,
}

/// Deterministic lifecycle state of a Gift production service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownState {
    Running,
    Draining { in_flight: usize },
    Stopped,
}

/// Errors produced by `ShutdownCoordinator` state transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownError {
    /// New work was rejected because the coordinator is draining or stopped.
    RejectingNewWork(ShutdownState),
    /// Attempted to complete work when no in-flight items were tracked.
    NoInFlightWork,
}

impl fmt::Display for ShutdownError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RejectingNewWork(state) => {
                write!(
                    f,
                    "rejecting new work while coordinator is in state {state:?}"
                )
            }
            Self::NoInFlightWork => f.write_str("cannot finish work: no in-flight requests"),
        }
    }
}

impl std::error::Error for ShutdownError {}

/// Deterministic `SIGTERM`/`SIGINT` graceful shutdown state machine:
/// `Running` -> `Draining { in_flight }` -> `Stopped`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownCoordinator {
    state: ShutdownState,
    in_flight: usize,
    signal: Option<ShutdownSignal>,
    rejected_work: usize,
}

impl Default for ShutdownCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl ShutdownCoordinator {
    /// Creates a new coordinator in the `Running` state with zero in-flight work.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: ShutdownState::Running,
            in_flight: 0,
            signal: None,
            rejected_work: 0,
        }
    }

    /// Returns the current lifecycle state.
    #[must_use]
    pub fn state(&self) -> ShutdownState {
        self.state
    }

    /// Returns the count of currently active in-flight work items.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// Returns the first shutdown signal received, if any.
    #[must_use]
    pub fn received_signal(&self) -> Option<ShutdownSignal> {
        self.signal
    }

    /// Returns the number of work admission attempts rejected during drain/stop.
    #[must_use]
    pub fn rejected_work(&self) -> usize {
        self.rejected_work
    }

    /// Returns `true` only while the coordinator is in `Running`.
    #[must_use]
    pub fn is_accepting_work(&self) -> bool {
        matches!(self.state, ShutdownState::Running)
    }

    /// Attempts to admit a new unit of work.
    ///
    /// Succeeds only in `Running`; rejects new work in `Draining` or `Stopped`.
    pub fn try_begin_work(&mut self) -> Result<usize, ShutdownError> {
        match self.state {
            ShutdownState::Running => {
                self.in_flight = self.in_flight.saturating_add(1);
                Ok(self.in_flight)
            }
            ShutdownState::Draining { .. } | ShutdownState::Stopped => {
                self.rejected_work = self.rejected_work.saturating_add(1);
                Err(ShutdownError::RejectingNewWork(self.state))
            }
        }
    }

    /// Marks one unit of in-flight work as completed.
    ///
    /// While `Draining`, decrements `in_flight` and transitions cleanly to
    /// `Stopped` once `in_flight == 0`.
    pub fn finish_work(&mut self) -> Result<ShutdownState, ShutdownError> {
        if self.in_flight == 0 {
            return Err(ShutdownError::NoInFlightWork);
        }
        self.in_flight -= 1;
        if let ShutdownState::Draining { .. } = self.state {
            if self.in_flight == 0 {
                self.state = ShutdownState::Stopped;
            } else {
                self.state = ShutdownState::Draining {
                    in_flight: self.in_flight,
                };
            }
        }
        Ok(self.state)
    }

    /// Initiates graceful shutdown upon receiving `SIGTERM` or `SIGINT`.
    ///
    /// Transitions `Running` -> `Draining { in_flight }` when work is active,
    /// or directly `Running` -> `Stopped` when `in_flight == 0`.
    pub fn trigger_shutdown(&mut self, signal: ShutdownSignal) -> ShutdownState {
        if self.signal.is_none() {
            self.signal = Some(signal);
        }
        if matches!(self.state, ShutdownState::Running) {
            if self.in_flight == 0 {
                self.state = ShutdownState::Stopped;
            } else {
                self.state = ShutdownState::Draining {
                    in_flight: self.in_flight,
                };
            }
        }
        self.state
    }

    /// Convenience helper for initiating shutdown on `SIGTERM`.
    pub fn on_sigterm(&mut self) -> ShutdownState {
        self.trigger_shutdown(ShutdownSignal::SigTerm)
    }

    /// Convenience helper for initiating shutdown on `SIGINT`.
    pub fn on_sigint(&mut self) -> ShutdownState {
        self.trigger_shutdown(ShutdownSignal::SigInt)
    }
}

/// Deterministic reproducible build attestation record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReproBuildAttestation {
    pub source_date_epoch: u64,
    pub compiler_version: String,
    pub target_triple: String,
    pub file_digests: BTreeMap<String, String>,
    pub root_digest: String,
}

impl ReproBuildAttestation {
    /// Serializes this attestation to a deterministic canonical JSON string.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push_str("{\"source_date_epoch\":");
        let _ = write!(out, "{}", self.source_date_epoch);
        out.push_str(",\"compiler_version\":\"");
        push_json_escaped(&mut out, &self.compiler_version);
        out.push_str("\",\"target_triple\":\"");
        push_json_escaped(&mut out, &self.target_triple);
        out.push_str("\",\"file_digests\":{");
        for (idx, (path, digest)) in self.file_digests.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            out.push('"');
            push_json_escaped(&mut out, path);
            out.push_str("\":\"");
            push_json_escaped(&mut out, digest);
            out.push('"');
        }
        out.push_str("},\"root_digest\":\"");
        push_json_escaped(&mut out, &self.root_digest);
        out.push_str("\"}");
        out
    }
}

/// Computes a deterministic `ReproBuildAttestation` from `SOURCE_DATE_EPOCH`
/// and a sorted map of canonical file paths to file contents.
#[must_use]
pub fn compute_repro_attestation(
    epoch: u64,
    files: &BTreeMap<String, String>,
) -> ReproBuildAttestation {
    let compiler_version = format!("giftc-{}", env!("CARGO_PKG_VERSION"));
    let target_triple = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
    compute_repro_attestation_with_meta(epoch, &compiler_version, &target_triple, files)
}

/// Computes a deterministic `ReproBuildAttestation` with explicit compiler
/// version and target triple metadata.
#[must_use]
pub fn compute_repro_attestation_with_meta(
    epoch: u64,
    compiler_version: &str,
    target_triple: &str,
    files: &BTreeMap<String, String>,
) -> ReproBuildAttestation {
    let mut file_digests = BTreeMap::new();
    for (path, content) in files {
        file_digests.insert(path.clone(), sha256_hex(content.as_bytes()));
    }
    let root_digest = compute_root_digest(epoch, compiler_version, target_triple, &file_digests);
    ReproBuildAttestation {
        source_date_epoch: epoch,
        compiler_version: compiler_version.to_owned(),
        target_triple: target_triple.to_owned(),
        file_digests,
        root_digest,
    }
}

/// Verifies that two build attestations are bitwise-reproducible and that
/// their `root_digest` matches their canonical contents.
#[must_use]
pub fn verify_reproducible(a: &ReproBuildAttestation, b: &ReproBuildAttestation) -> bool {
    if a != b {
        return false;
    }
    let expected = compute_root_digest(
        a.source_date_epoch,
        &a.compiler_version,
        &a.target_triple,
        &a.file_digests,
    );
    !a.root_digest.is_empty() && a.root_digest == expected
}

fn compute_root_digest(
    epoch: u64,
    compiler_version: &str,
    target_triple: &str,
    file_digests: &BTreeMap<String, String>,
) -> String {
    let mut payload = Vec::new();
    payload.extend_from_slice(b"GIFT-REPRO-V1\n");
    payload.extend_from_slice(&epoch.to_be_bytes());
    push_len_prefixed(&mut payload, compiler_version.as_bytes());
    push_len_prefixed(&mut payload, target_triple.as_bytes());
    payload.extend_from_slice(&(file_digests.len() as u64).to_be_bytes());
    for (path, digest) in file_digests {
        push_len_prefixed(&mut payload, path.as_bytes());
        push_len_prefixed(&mut payload, digest.as_bytes());
    }
    sha256_hex(&payload)
}

fn push_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn push_json_escaped(out: &mut String, input: &str) {
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
}

/// Computes FIPS 180-4 SHA-256 via the canonical `sha2` crate returning 64-char lowercase hex.
fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(data);
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_string_redacts_debug_and_display() {
        let raw = "sk_live_9876543210_super_secret";
        let secret = SecretString::new(raw);

        assert_eq!(format!("{secret}"), "[REDACTED]");
        assert_eq!(format!("{secret:?}"), "[REDACTED]");
        assert!(!format!("{secret}").contains(raw));
        assert!(!format!("{secret:?}").contains(raw));
        assert_eq!(secret.expose_secret(), raw);
        assert_eq!(secret.len(), raw.len());
        assert!(!secret.is_empty());
    }

    #[test]
    fn secret_string_constant_time_equality() {
        let a = SecretString::from("token-alpha");
        let b = SecretString::from(String::from("token-alpha"));
        let c = SecretString::from("token-beta!");
        let d = SecretString::from("short");

        assert!(a.ct_eq(&b));
        assert!(!a.ct_eq(&c));
        assert!(!a.ct_eq(&d));
    }

    #[test]
    fn shutdown_coordinator_drains_in_flight_work_on_sigterm() {
        let mut coord = ShutdownCoordinator::new();
        assert_eq!(coord.state(), ShutdownState::Running);
        assert!(coord.is_accepting_work());

        assert_eq!(coord.try_begin_work(), Ok(1));
        assert_eq!(coord.try_begin_work(), Ok(2));
        assert_eq!(coord.in_flight(), 2);

        let draining = coord.on_sigterm();
        assert_eq!(draining, ShutdownState::Draining { in_flight: 2 });
        assert_eq!(coord.received_signal(), Some(ShutdownSignal::SigTerm));
        assert!(!coord.is_accepting_work());

        // New work must be rejected while draining.
        assert_eq!(
            coord.try_begin_work(),
            Err(ShutdownError::RejectingNewWork(ShutdownState::Draining {
                in_flight: 2
            }))
        );
        assert_eq!(coord.rejected_work(), 1);

        // First completion decrements in-flight count but remains Draining.
        assert_eq!(
            coord.finish_work(),
            Ok(ShutdownState::Draining { in_flight: 1 })
        );
        assert_eq!(coord.in_flight(), 1);

        // Final completion transitions cleanly to Stopped.
        assert_eq!(coord.finish_work(), Ok(ShutdownState::Stopped));
        assert_eq!(coord.in_flight(), 0);
        assert_eq!(coord.state(), ShutdownState::Stopped);

        // Work remains rejected after reaching Stopped.
        assert_eq!(
            coord.try_begin_work(),
            Err(ShutdownError::RejectingNewWork(ShutdownState::Stopped))
        );
        assert_eq!(coord.rejected_work(), 2);
        assert_eq!(coord.finish_work(), Err(ShutdownError::NoInFlightWork));
    }

    #[test]
    fn shutdown_coordinator_stops_immediately_on_sigint_when_idle() {
        let mut coord = ShutdownCoordinator::default();
        assert_eq!(coord.on_sigint(), ShutdownState::Stopped);
        assert_eq!(coord.received_signal(), Some(ShutdownSignal::SigInt));
        assert_eq!(coord.state(), ShutdownState::Stopped);

        // Subsequent signals are idempotent and preserve the first signal.
        assert_eq!(coord.on_sigterm(), ShutdownState::Stopped);
        assert_eq!(coord.received_signal(), Some(ShutdownSignal::SigInt));
    }

    #[test]
    fn sha256_matches_fips_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn repro_attestation_is_deterministic_and_verifies_identically() {
        let mut files_a = BTreeMap::new();
        files_a.insert("src/vault.gift".to_owned(), "module vault;".to_owned());
        files_a.insert("src/ledger.gift".to_owned(), "module ledger;".to_owned());
        files_a.insert("src/main.gift".to_owned(), "module main;".to_owned());

        let mut files_b = BTreeMap::new();
        files_b.insert("src/main.gift".to_owned(), "module main;".to_owned());
        files_b.insert("src/ledger.gift".to_owned(), "module ledger;".to_owned());
        files_b.insert("src/vault.gift".to_owned(), "module vault;".to_owned());

        let att_a = compute_repro_attestation(1_700_000_000, &files_a);
        let att_b = compute_repro_attestation(1_700_000_000, &files_b);

        assert!(verify_reproducible(&att_a, &att_b));
        assert_eq!(att_a.to_json(), att_b.to_json());
        assert_eq!(att_a.file_digests.len(), 3);
        assert_eq!(att_a.root_digest.len(), 64);
    }

    #[test]
    fn repro_attestation_detects_drift_and_forged_root_digest() {
        let mut files_a = BTreeMap::new();
        files_a.insert(
            "src/main.gift".to_owned(),
            "fn main() -> i64 { 0 }".to_owned(),
        );

        let mut files_b = BTreeMap::new();
        files_b.insert(
            "src/main.gift".to_owned(),
            "fn main() -> i64 { 1 }".to_owned(),
        );

        let att_a = compute_repro_attestation(0, &files_a);
        let att_b = compute_repro_attestation(0, &files_b);
        let att_diff_epoch = compute_repro_attestation(1, &files_a);

        assert!(!verify_reproducible(&att_a, &att_b));
        assert!(!verify_reproducible(&att_a, &att_diff_epoch));

        // Even if both copies share a forged root_digest, verification must fail.
        let mut forged_1 = att_a.clone();
        forged_1.root_digest = "0".repeat(64);
        let forged_2 = forged_1.clone();
        assert!(!verify_reproducible(&forged_1, &forged_2));
    }

    #[test]
    fn repro_attestation_to_json_is_canonical_and_escaped() {
        let mut files = BTreeMap::new();
        files.insert("src/a\"b.gift".to_owned(), "module a;".to_owned());
        files.insert("src/0_first.gift".to_owned(), "module first;".to_owned());

        let att = compute_repro_attestation_with_meta(42, "giftc-1.0.0", "x86_64-linux", &files);
        let json = att.to_json();

        assert!(json.starts_with("{\"source_date_epoch\":42,"));
        assert!(json.contains("\"compiler_version\":\"giftc-1.0.0\""));
        assert!(json.contains("\"target_triple\":\"x86_64-linux\""));
        assert!(json.contains("\"src/a\\\"b.gift\":\""));
        let pos_first = json.find("src/0_first.gift").expect("first key present");
        let pos_second = json.find("src/a\\\"b.gift").expect("second key present");
        assert!(pos_first < pos_second);
        assert!(json.ends_with(&format!("\"root_digest\":\"{}\"}}", att.root_digest)));
    }
}
