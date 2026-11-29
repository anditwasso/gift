// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
#![forbid(unsafe_code)]

//! Cross-platform bit-reproducible build keys and `BTreeMap`-backed bounded LRU content-addressed artifact cache.
//!
//! Responsibilities:
//! - Defines [`ReproBuildInput`] and [`BuildKey`], computing deterministic BLAKE3 digests over
//!   lexicographically sorted module paths, source bytes, compiler version, and target profile via
//!   [`compute_permutation_invariant_key`].
//! - Strips timestamps, host absolute paths (POSIX/Windows), and environment-variable noise.
//! - Provides [`ContentAddressedArtifactCache`], a dual-`BTreeMap` bounded LRU content-addressed cache
//!   supporting [`ContentAddressedArtifactCache::lookup`], [`ContentAddressedArtifactCache::insert`],
//!   and [`ContentAddressedArtifactCache::verify_cross_order_reproducibility`].
//! - Binds SLSA provenance declarations strictly to named specification version `SLSA v1.0`
//!   (`https://slsa.dev/provenance/v1`) and verifies dual independent rebuild digest consistency
//!   via [`verify_rebuild_digest_consistency`].

use crate::composition_root_gen::TargetProfile;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::{self, Write};

/// Domain separation prefix for permutation-invariant build keys.
pub const REPRO_BUILD_KEY_DOMAIN: &[u8] = b"gift.repro_build_key.v1\0";

/// Domain separation prefix for cached artifact integrity digests.
pub const ARTIFACT_DIGEST_DOMAIN: &[u8] = b"gift.repro_artifact.v1\0";

/// Lowercase hex length of a 32-byte BLAKE3 digest.
pub const REPRO_KEY_HEX_LEN: usize = 64;

/// Named SLSA specification version required on all Gift supply-chain provenance declarations.
pub const SLSA_SPEC_VERSION: &str = "SLSA v1.0";

/// Canonical `in-toto` Statement v1 type URI.
pub const SLSA_IN_TOTO_STATEMENT_TYPE: &str = "https://in-toto.io/Statement/v1";

/// Canonical SLSA v1.0 provenance predicate URI.
pub const SLSA_PROVENANCE_PREDICATE_TYPE: &str = "https://slsa.dev/provenance/v1";

/// Named SLSA v1.0 build track target label (always bound to `SLSA v1.0`).
pub const SLSA_BUILD_LEVEL_LABEL: &str = "SLSA v1.0 Build L3";

/// 32-byte deterministic BLAKE3 content-addressed build key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BuildKey(pub [u8; 32]);

impl BuildKey {
    /// Returns the underlying 32-byte digest.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Encodes the 32-byte digest as a 64-character lowercase hex string.
    pub fn to_hex(&self) -> String {
        bytes_to_hex(&self.0)
    }
}

impl fmt::Display for BuildKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &byte in &self.0 {
            f.write_char(nibble_to_hex_char(byte >> 4))?;
            f.write_char(nibble_to_hex_char(byte & 0x0f))?;
        }
        Ok(())
    }
}

/// Single module build input used to derive a cross-platform reproducible build key.
///
/// Non-semantic host metadata (`host_workspace_root`, `build_timestamp_ms`, `env_noise`)
/// is explicitly stripped/ignored during key computation so builds across different
/// hosts, operating systems, timestamps, and environments produce bit-identical keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReproBuildInput {
    /// Module path (may contain host workspace prefix, backslashes, or redundant segments).
    pub module_path: String,
    /// Raw module source bytes.
    pub source_bytes: Vec<u8>,
    /// Compiler version identifier (e.g. `"giftc-1.0.0"`).
    pub compiler_version: String,
    /// Target profile identifier (e.g. `"server"`, `"wasm"`, `"embedded"`, `"dst"`).
    pub target_profile: String,
    /// Optional host absolute workspace root to strip from `module_path`.
    pub host_workspace_root: Option<String>,
    /// Optional host build timestamp in milliseconds (stripped from digest).
    pub build_timestamp_ms: Option<u64>,
    /// Optional host environment variables (stripped from digest).
    pub env_noise: BTreeMap<String, String>,
}

impl ReproBuildInput {
    /// Creates a clean reproducible build input with no host noise fields set.
    pub fn new(
        module_path: impl Into<String>,
        source_bytes: Vec<u8>,
        compiler_version: impl Into<String>,
        target_profile: impl Into<String>,
    ) -> Self {
        Self {
            module_path: module_path.into(),
            source_bytes,
            compiler_version: compiler_version.into(),
            target_profile: target_profile.into(),
            host_workspace_root: None,
            build_timestamp_ms: None,
            env_noise: BTreeMap::new(),
        }
    }

    /// Creates a reproducible build input from a strongly-typed [`TargetProfile`].
    pub fn from_target_profile(
        module_path: impl Into<String>,
        source_bytes: Vec<u8>,
        compiler_version: impl Into<String>,
        profile: TargetProfile,
    ) -> Self {
        Self::new(
            module_path,
            source_bytes,
            compiler_version,
            profile.as_str(),
        )
    }

    /// Attaches host workspace root, timestamp, and environment noise (all stripped during hashing).
    pub fn with_host_noise(
        mut self,
        host_workspace_root: Option<String>,
        build_timestamp_ms: Option<u64>,
        env_noise: BTreeMap<String, String>,
    ) -> Self {
        self.host_workspace_root = host_workspace_root;
        self.build_timestamp_ms = build_timestamp_ms;
        self.env_noise = env_noise;
        self
    }
}

/// Normalizes a module path into a canonical relative POSIX path, stripping any
/// host workspace prefix, Windows drive letters, backslashes, leading slashes,
/// and redundant `.` / `..` segments.
pub fn canonicalize_module_path(raw_path: &str, host_workspace_root: Option<&str>) -> String {
    let normalized_raw = normalize_slashes(raw_path.trim());
    let stripped = match host_workspace_root {
        Some(root) if !root.trim().is_empty() => {
            let normalized_root = normalize_slashes(root.trim());
            let trimmed_root = normalized_root.trim_end_matches('/');
            strip_prefix_case_aware(normalized_raw.as_ref(), trimmed_root)
        }
        _ => normalized_raw.as_ref(),
    };

    let without_drive = strip_windows_drive_prefix(stripped);
    let estimated_segments = without_drive.bytes().filter(|&b| b == b'/').count() + 1;
    let mut segments: Vec<&str> = Vec::with_capacity(estimated_segments);
    for segment in without_drive.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                let _ = segments.pop();
            }
            part => segments.push(part),
        }
    }
    segments.join("/")
}

/// Computes a permutation-invariant, bit-exact BLAKE3 [`BuildKey`] over `inputs`.
///
/// Each input is canonicalized by:
/// 1. Stripping host workspace roots, drive prefixes, and path separator differences;
/// 2. Trimming `compiler_version` and lowercasing/trimming `target_profile`;
/// 3. Ignoring `build_timestamp_ms` and `env_noise` completely;
/// 4. Sorting all canonical entries lexicographically by
///    `(canonical_module_path, compiler_version, target_profile, source_bytes)`;
/// 5. Hashing domain prefix, entry count, and length-prefixed fields with BLAKE3.
pub fn compute_permutation_invariant_key(inputs: &[ReproBuildInput]) -> BuildKey {
    let mut canonical_entries: Vec<(String, &str, Cow<'_, str>, &[u8])> =
        Vec::with_capacity(inputs.len());
    for input in inputs {
        let canonical_path =
            canonicalize_module_path(&input.module_path, input.host_workspace_root.as_deref());
        let compiler_version = input.compiler_version.trim();
        let trimmed_profile = input.target_profile.trim();
        let target_profile = if trimmed_profile.bytes().any(|b| b.is_ascii_uppercase()) {
            Cow::Owned(trimmed_profile.to_ascii_lowercase())
        } else {
            Cow::Borrowed(trimmed_profile)
        };
        canonical_entries.push((
            canonical_path,
            compiler_version,
            target_profile,
            input.source_bytes.as_slice(),
        ));
    }

    canonical_entries.sort();

    let mut hasher = blake3::Hasher::new();
    hasher.update(REPRO_BUILD_KEY_DOMAIN);
    hasher.update(&(canonical_entries.len() as u64).to_le_bytes());

    for (path, compiler_ver, profile, source_bytes) in &canonical_entries {
        update_len_prefixed(&mut hasher, path.as_bytes());
        update_len_prefixed(&mut hasher, compiler_ver.as_bytes());
        update_len_prefixed(&mut hasher, profile.as_bytes());
        update_len_prefixed(&mut hasher, source_bytes);
    }

    let digest = hasher.finalize();
    BuildKey(*digest.as_bytes())
}

/// Computes a domain-separated BLAKE3 integrity digest for cached artifact bytes.
pub fn compute_artifact_digest(artifact_bytes: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(ARTIFACT_DIGEST_DOMAIN);
    update_len_prefixed(&mut hasher, artifact_bytes);
    *hasher.finalize().as_bytes()
}

/// Stored artifact entry inside [`ContentAddressedArtifactCache`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedArtifact {
    pub key: BuildKey,
    pub artifact_bytes: Vec<u8>,
    pub artifact_digest: [u8; 32],
    pub last_access_tick: u64,
}

/// Deterministic telemetry snapshot for [`ContentAddressedArtifactCache`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheStats {
    pub entry_count: usize,
    pub byte_count: usize,
    pub max_entries: usize,
    pub max_bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Result returned when cross-order build reproducibility verification succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReproducibilityReport {
    pub canonical_key: BuildKey,
    pub key_hex: String,
    pub input_count: usize,
    pub cache_hit: bool,
    pub artifact_digest_hex: Option<String>,
}

/// SLSA v1.0 provenance declaration bound to a reproducible build run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlsaProvenanceBinding {
    pub statement_type: String,
    pub spec_version: String,
    pub predicate_type: String,
    pub build_level: String,
    pub build_type: String,
    pub builder_id: String,
    pub canonical_build_key_hex: String,
    pub target_profile: String,
    pub compiler_version: String,
}

impl SlsaProvenanceBinding {
    /// Creates a new provenance declaration strictly bound to `SLSA v1.0`
    /// (`https://slsa.dev/provenance/v1`, `https://in-toto.io/Statement/v1`).
    #[must_use]
    pub fn v1_0(
        builder_id: impl Into<String>,
        build_type: impl Into<String>,
        canonical_build_key: BuildKey,
        target_profile: impl Into<String>,
        compiler_version: impl Into<String>,
    ) -> Self {
        Self {
            statement_type: SLSA_IN_TOTO_STATEMENT_TYPE.to_string(),
            spec_version: SLSA_SPEC_VERSION.to_string(),
            predicate_type: SLSA_PROVENANCE_PREDICATE_TYPE.to_string(),
            build_level: SLSA_BUILD_LEVEL_LABEL.to_string(),
            build_type: build_type.into(),
            builder_id: builder_id.into(),
            canonical_build_key_hex: canonical_build_key.to_hex(),
            target_profile: target_profile.into(),
            compiler_version: compiler_version.into(),
        }
    }

    /// Validates that this declaration strictly binds the named `SLSA v1.0` specification version,
    /// `in-toto` Statement v1 envelope, predicate URI, non-empty builder metadata, and 64-hex build key.
    pub fn validate_spec_binding(&self) -> Result<(), ReproducibilityError> {
        if self.spec_version != SLSA_SPEC_VERSION {
            return Err(ReproducibilityError::UnsupportedSlsaSpecVersion {
                expected: SLSA_SPEC_VERSION.to_string(),
                actual: self.spec_version.clone(),
            });
        }
        if self.statement_type != SLSA_IN_TOTO_STATEMENT_TYPE {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "statement_type".to_string(),
                reason: format!(
                    "expected '{}', got '{}'",
                    SLSA_IN_TOTO_STATEMENT_TYPE, self.statement_type
                ),
            });
        }
        if self.predicate_type != SLSA_PROVENANCE_PREDICATE_TYPE {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "predicate_type".to_string(),
                reason: format!(
                    "expected '{}', got '{}'",
                    SLSA_PROVENANCE_PREDICATE_TYPE, self.predicate_type
                ),
            });
        }
        if !self.build_level.starts_with(SLSA_SPEC_VERSION) {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "build_level".to_string(),
                reason: format!(
                    "build_level '{}' must be explicitly prefixed with '{}'",
                    self.build_level, SLSA_SPEC_VERSION
                ),
            });
        }
        if self.builder_id.trim().is_empty() {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "builder_id".to_string(),
                reason: "builder_id must be non-empty".to_string(),
            });
        }
        if self.build_type.trim().is_empty() {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "build_type".to_string(),
                reason: "build_type must be non-empty".to_string(),
            });
        }
        if !is_lower_hex_64(&self.canonical_build_key_hex) {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: "canonical_build_key_hex".to_string(),
                reason: "expected 64 lowercase hexadecimal characters".to_string(),
            });
        }
        Ok(())
    }
}

/// Content-addressed digest record for a single artifact produced by an independent rebuild run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebuildArtifactDigest {
    pub artifact_path: String,
    pub blake3_hex: String,
    pub size_bytes: u64,
}

/// Complete manifest emitted by one independent clean-room build run for rebuild comparison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebuildRunManifest {
    pub run_id: String,
    pub provenance: SlsaProvenanceBinding,
    pub artifacts: BTreeMap<String, RebuildArtifactDigest>,
}

impl RebuildRunManifest {
    /// Builds a deterministic [`RebuildRunManifest`] from `(relative_path, bytes)` pairs.
    #[must_use]
    pub fn from_artifacts(
        run_id: impl Into<String>,
        provenance: SlsaProvenanceBinding,
        artifacts: &[(&str, &[u8])],
    ) -> Self {
        let mut map = BTreeMap::new();
        for &(raw_path, bytes) in artifacts {
            let canonical_path = canonicalize_module_path(raw_path, None);
            let digest = compute_artifact_digest(bytes);
            map.insert(
                canonical_path.clone(),
                RebuildArtifactDigest {
                    artifact_path: canonical_path,
                    blake3_hex: bytes_to_hex(&digest),
                    size_bytes: bytes.len() as u64,
                },
            );
        }
        Self {
            run_id: run_id.into(),
            provenance,
            artifacts: map,
        }
    }
}

/// Verification report returned when two independent rebuild manifests converge bit-for-bit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RebuildConsistencyReport {
    pub slsa_spec_version: String,
    pub predicate_type: String,
    pub canonical_build_key_hex: String,
    pub run_a_id: String,
    pub run_b_id: String,
    pub verified_artifact_count: usize,
    pub consistent: bool,
}

/// Structured error returned when cross-order reproducibility, SLSA provenance binding,
/// or dual-rebuild artifact consistency fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReproducibilityError {
    KeyDivergence {
        key_a: String,
        key_b: String,
    },
    ArtifactIntegrityMismatch {
        key: String,
        expected_digest: String,
        actual_digest: String,
    },
    UnsupportedSlsaSpecVersion {
        expected: String,
        actual: String,
    },
    InvalidProvenanceBinding {
        field: String,
        reason: String,
    },
    RebuildArtifactSetMismatch {
        only_in_run_a: Vec<String>,
        only_in_run_b: Vec<String>,
    },
    RebuildDigestMismatch {
        artifact_path: String,
        run_a_digest: String,
        run_b_digest: String,
    },
}

impl fmt::Display for ReproducibilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyDivergence { key_a, key_b } => {
                write!(
                    f,
                    "cross-order build key divergence: order_a={key_a}, order_b={key_b}"
                )
            }
            Self::ArtifactIntegrityMismatch {
                key,
                expected_digest,
                actual_digest,
            } => {
                write!(
                    f,
                    "cached artifact integrity mismatch for key {key}: expected={expected_digest}, actual={actual_digest}"
                )
            }
            Self::UnsupportedSlsaSpecVersion { expected, actual } => {
                write!(
                    f,
                    "unsupported SLSA provenance specification version: expected='{expected}', actual='{actual}'"
                )
            }
            Self::InvalidProvenanceBinding { field, reason } => {
                write!(f, "invalid SLSA provenance binding field '{field}': {reason}")
            }
            Self::RebuildArtifactSetMismatch {
                only_in_run_a,
                only_in_run_b,
            } => {
                write!(
                    f,
                    "rebuild artifact set mismatch: only_in_run_a={only_in_run_a:?}, only_in_run_b={only_in_run_b:?}"
                )
            }
            Self::RebuildDigestMismatch {
                artifact_path,
                run_a_digest,
                run_b_digest,
            } => {
                write!(
                    f,
                    "rebuild digest mismatch for '{artifact_path}': run_a={run_a_digest}, run_b={run_b_digest}"
                )
            }
        }
    }
}

impl std::error::Error for ReproducibilityError {}

/// Verifies that two independent clean-room rebuild runs both bind `SLSA v1.0`,
/// share the same canonical build key, and emit bit-identical artifact digests and sizes.
pub fn verify_rebuild_digest_consistency(
    run_a: &RebuildRunManifest,
    run_b: &RebuildRunManifest,
) -> Result<RebuildConsistencyReport, ReproducibilityError> {
    run_a.provenance.validate_spec_binding()?;
    run_b.provenance.validate_spec_binding()?;

    if !ct_eq_ascii_bytes(
        run_a.provenance.canonical_build_key_hex.as_bytes(),
        run_b.provenance.canonical_build_key_hex.as_bytes(),
    ) {
        return Err(ReproducibilityError::KeyDivergence {
            key_a: run_a.provenance.canonical_build_key_hex.clone(),
            key_b: run_b.provenance.canonical_build_key_hex.clone(),
        });
    }

    let only_in_run_a: Vec<String> = run_a
        .artifacts
        .keys()
        .filter(|path| !run_b.artifacts.contains_key(*path))
        .cloned()
        .collect();
    let only_in_run_b: Vec<String> = run_b
        .artifacts
        .keys()
        .filter(|path| !run_a.artifacts.contains_key(*path))
        .cloned()
        .collect();

    if !only_in_run_a.is_empty() || !only_in_run_b.is_empty() {
        return Err(ReproducibilityError::RebuildArtifactSetMismatch {
            only_in_run_a,
            only_in_run_b,
        });
    }

    for (path, art_a) in &run_a.artifacts {
        let Some(art_b) = run_b.artifacts.get(path) else {
            return Err(ReproducibilityError::RebuildArtifactSetMismatch {
                only_in_run_a: vec![path.clone()],
                only_in_run_b: Vec::new(),
            });
        };
        if !is_lower_hex_64(&art_a.blake3_hex) || !is_lower_hex_64(&art_b.blake3_hex) {
            return Err(ReproducibilityError::InvalidProvenanceBinding {
                field: format!("artifacts.{path}.blake3_hex"),
                reason: "expected 64 lowercase hexadecimal characters".to_string(),
            });
        }
        let digests_match =
            ct_eq_ascii_bytes(art_a.blake3_hex.as_bytes(), art_b.blake3_hex.as_bytes());
        if !digests_match || art_a.size_bytes != art_b.size_bytes {
            return Err(ReproducibilityError::RebuildDigestMismatch {
                artifact_path: path.clone(),
                run_a_digest: art_a.blake3_hex.clone(),
                run_b_digest: art_b.blake3_hex.clone(),
            });
        }
    }

    Ok(RebuildConsistencyReport {
        slsa_spec_version: SLSA_SPEC_VERSION.to_string(),
        predicate_type: SLSA_PROVENANCE_PREDICATE_TYPE.to_string(),
        canonical_build_key_hex: run_a.provenance.canonical_build_key_hex.clone(),
        run_a_id: run_a.run_id.clone(),
        run_b_id: run_b.run_id.clone(),
        verified_artifact_count: run_a.artifacts.len(),
        consistent: true,
    })
}

/// Bounded LRU content-addressed artifact cache backed strictly by `BTreeMap`.
///
/// Maintains dual deterministic indices:
/// - `entries: BTreeMap<BuildKey, CachedArtifact>` for O(log N) content-addressed lookups;
/// - `lru_index: BTreeMap<u64, BuildKey>` keyed by monotonic access tick for O(log N) LRU eviction.
#[derive(Debug, Clone)]
pub struct ContentAddressedArtifactCache {
    max_entries: usize,
    max_bytes: usize,
    current_bytes: usize,
    access_clock: u64,
    entries: BTreeMap<BuildKey, CachedArtifact>,
    lru_index: BTreeMap<u64, BuildKey>,
    hits: u64,
    misses: u64,
    evictions: u64,
}

impl ContentAddressedArtifactCache {
    /// Creates a new bounded LRU cache enforcing both entry-count and byte-size limits.
    pub fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            max_entries,
            max_bytes,
            current_bytes: 0,
            access_clock: 0,
            entries: BTreeMap::new(),
            lru_index: BTreeMap::new(),
            hits: 0,
            misses: 0,
            evictions: 0,
        }
    }

    /// Creates a bounded LRU cache limited only by maximum entry count.
    pub fn with_max_entries(max_entries: usize) -> Self {
        Self::new(max_entries, usize::MAX)
    }

    /// Looks up a cached artifact by [`BuildKey`], refreshing its LRU recency on hit.
    pub fn lookup(&mut self, key: &BuildKey) -> Option<&[u8]> {
        if let Some(entry) = self.entries.get_mut(key) {
            let old_tick = entry.last_access_tick;
            self.access_clock += 1;
            let new_tick = self.access_clock;
            entry.last_access_tick = new_tick;
            self.lru_index.remove(&old_tick);
            self.lru_index.insert(new_tick, *key);
            self.hits += 1;
            Some(entry.artifact_bytes.as_slice())
        } else {
            self.misses += 1;
            None
        }
    }

    /// Inspects a cached artifact entry without mutating LRU order or hit/miss counters.
    pub fn peek(&self, key: &BuildKey) -> Option<&CachedArtifact> {
        self.entries.get(key)
    }

    /// Returns `true` if the cache currently contains an entry for `key`.
    pub fn contains_key(&self, key: &BuildKey) -> bool {
        self.entries.contains_key(key)
    }

    /// Inserts an artifact under `key`, evicting least-recently-used entries as needed
    /// to respect `max_entries` and `max_bytes`.
    ///
    /// Returns `false` (without storing) if `max_entries == 0` or `artifact_bytes.len() > max_bytes`.
    pub fn insert(&mut self, key: BuildKey, artifact_bytes: Vec<u8>) -> bool {
        if self.max_entries == 0 || artifact_bytes.len() > self.max_bytes {
            return false;
        }

        if let Some(previous) = self.entries.remove(&key) {
            self.lru_index.remove(&previous.last_access_tick);
            self.current_bytes = self
                .current_bytes
                .saturating_sub(previous.artifact_bytes.len());
        }

        let incoming_len = artifact_bytes.len();
        while self.entries.len() >= self.max_entries
            || self.current_bytes.saturating_add(incoming_len) > self.max_bytes
        {
            let Some((_, oldest_key)) = self.lru_index.pop_first() else {
                break;
            };
            if let Some(evicted) = self.entries.remove(&oldest_key) {
                self.current_bytes = self
                    .current_bytes
                    .saturating_sub(evicted.artifact_bytes.len());
                self.evictions += 1;
            }
        }

        let artifact_digest = compute_artifact_digest(&artifact_bytes);
        self.access_clock += 1;
        let tick = self.access_clock;
        self.current_bytes += incoming_len;
        self.entries.insert(
            key,
            CachedArtifact {
                key,
                artifact_bytes,
                artifact_digest,
                last_access_tick: tick,
            },
        );
        self.lru_index.insert(tick, key);
        true
    }

    /// Verifies that two differently ordered (or differently host-annotated) build input
    /// sequences produce bit-identical [`BuildKey`]s and, if cached, resolve to an
    /// integrity-verified artifact entry.
    pub fn verify_cross_order_reproducibility(
        &self,
        order_a: &[ReproBuildInput],
        order_b: &[ReproBuildInput],
    ) -> Result<ReproducibilityReport, ReproducibilityError> {
        let key_a = compute_permutation_invariant_key(order_a);
        let key_b = compute_permutation_invariant_key(order_b);

        if key_a != key_b {
            return Err(ReproducibilityError::KeyDivergence {
                key_a: key_a.to_hex(),
                key_b: key_b.to_hex(),
            });
        }

        if let Some(entry) = self.entries.get(&key_a) {
            let actual_digest = compute_artifact_digest(&entry.artifact_bytes);
            if actual_digest != entry.artifact_digest {
                return Err(ReproducibilityError::ArtifactIntegrityMismatch {
                    key: key_a.to_hex(),
                    expected_digest: bytes_to_hex(&entry.artifact_digest),
                    actual_digest: bytes_to_hex(&actual_digest),
                });
            }
            Ok(ReproducibilityReport {
                canonical_key: key_a,
                key_hex: key_a.to_hex(),
                input_count: order_a.len(),
                cache_hit: true,
                artifact_digest_hex: Some(bytes_to_hex(&actual_digest)),
            })
        } else {
            Ok(ReproducibilityReport {
                canonical_key: key_a,
                key_hex: key_a.to_hex(),
                input_count: order_a.len(),
                cache_hit: false,
                artifact_digest_hex: None,
            })
        }
    }

    /// Returns the current number of cached artifacts.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when the cache holds zero entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the total byte size of all currently cached artifacts.
    pub fn current_bytes(&self) -> usize {
        self.current_bytes
    }

    /// Returns deterministic cache telemetry counters.
    pub fn stats(&self) -> CacheStats {
        CacheStats {
            entry_count: self.entries.len(),
            byte_count: self.current_bytes,
            max_entries: self.max_entries,
            max_bytes: self.max_bytes,
            hits: self.hits,
            misses: self.misses,
            evictions: self.evictions,
        }
    }

    /// Removes all cached entries while preserving configured bounds.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.lru_index.clear();
        self.current_bytes = 0;
    }
}

fn is_lower_hex_64(value: &str) -> bool {
    value.len() == REPRO_KEY_HEX_LEN
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn ct_eq_ascii_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(x ^ y);
    }
    core::hint::black_box(diff) == 0
}

fn update_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn normalize_slashes(path: &str) -> Cow<'_, str> {
    let mut needs_norm = false;
    let mut prev_slash = false;
    for &b in path.as_bytes() {
        if b == b'\\' {
            needs_norm = true;
            break;
        }
        if b == b'/' {
            if prev_slash {
                needs_norm = true;
                break;
            }
            prev_slash = true;
        } else {
            prev_slash = false;
        }
    }
    if !needs_norm {
        return Cow::Borrowed(path);
    }
    let mut out = String::with_capacity(path.len());
    let mut prev_slash = false;
    for ch in path.chars() {
        let normalized = if ch == '\\' { '/' } else { ch };
        if normalized == '/' {
            if !prev_slash {
                out.push('/');
            }
            prev_slash = true;
        } else {
            out.push(normalized);
            prev_slash = false;
        }
    }
    Cow::Owned(out)
}

fn strip_prefix_case_aware<'a>(path: &'a str, root: &str) -> &'a str {
    if root.is_empty() {
        return path;
    }
    if let Some(rest) = path.strip_prefix(root)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return rest.trim_start_matches('/');
    }
    // Handle case-insensitive Windows drive letter (e.g. lowercase vs uppercase drive prefix).
    if let (Some(prefix), Some(rest)) = (path.get(..root.len()), path.get(root.len()..))
        && prefix.eq_ignore_ascii_case(root)
        && (rest.is_empty() || rest.starts_with('/'))
    {
        return rest.trim_start_matches('/');
    }
    path
}

fn strip_windows_drive_prefix(path: &str) -> &str {
    let bytes = path.as_bytes();
    if let (Some(&first), Some(&second), Some(rest)) = (bytes.first(), bytes.get(1), path.get(2..))
        && first.is_ascii_alphabetic()
        && second == b':'
    {
        rest
    } else {
        path
    }
}

fn nibble_to_hex_char(nibble: u8) -> char {
    match nibble & 0x0f {
        d @ 0..=9 => (b'0' + d) as char,
        d => (b'a' + d.saturating_sub(10)) as char,
    }
}

fn bytes_to_hex(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(REPRO_KEY_HEX_LEN);
    for &byte in bytes {
        out.push(nibble_to_hex_char(byte >> 4));
        out.push(nibble_to_hex_char(byte & 0x0f));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_inputs() -> [ReproBuildInput; 3] {
        [
            ReproBuildInput::new(
                "crates/app/src/main.gf",
                b"design Main { fn run() -> Int = 1 }".to_vec(),
                "giftc-1.0.0",
                "server",
            ),
            ReproBuildInput::new(
                "crates/app/src/ledger.gf",
                b"design Ledger { fn append(x: Int) -> Int = x }".to_vec(),
                "giftc-1.0.0",
                "server",
            ),
            ReproBuildInput::new(
                "crates/app/src/policy.gf",
                b"design Policy { fn allow() -> Bool = true }".to_vec(),
                "giftc-1.0.0",
                "server",
            ),
        ]
    }

    #[test]
    fn permutation_invariant_key_matches_across_all_module_orders() {
        let [a, b, c] = sample_inputs();
        let baseline = compute_permutation_invariant_key(&[a.clone(), b.clone(), c.clone()]);
        assert_eq!(baseline.to_hex().len(), REPRO_KEY_HEX_LEN);

        let permutations = [
            vec![a.clone(), c.clone(), b.clone()],
            vec![b.clone(), a.clone(), c.clone()],
            vec![b.clone(), c.clone(), a.clone()],
            vec![c.clone(), a.clone(), b.clone()],
            vec![c, b, a],
        ];

        for perm in &permutations {
            let key = compute_permutation_invariant_key(perm);
            assert_eq!(key.as_bytes(), baseline.as_bytes());
            assert_eq!(key.to_hex(), baseline.to_hex());
        }
    }

    #[test]
    fn noise_stripping_removes_timestamps_host_paths_and_env_vars() {
        let mut linux_env = BTreeMap::new();
        linux_env.insert("USER".to_string(), "ci-runner".to_string());
        linux_env.insert("HOME".to_string(), "/srv/ci-runner".to_string());
        linux_env.insert("SOURCE_DATE_EPOCH".to_string(), "1700000001".to_string());

        let linux_build = vec![
            ReproBuildInput::new(
                "/srv/ci-runner/workspace/gift/crates/app/src/main.gf",
                b"fn main() = 42".to_vec(),
                "giftc-1.0.0",
                "server",
            )
            .with_host_noise(
                Some("/srv/ci-runner/workspace/gift".to_string()),
                Some(1_700_000_000_123),
                linux_env,
            ),
            ReproBuildInput::new(
                "/srv/ci-runner/workspace/gift/crates/app/src/util.gf",
                b"fn util() = 7".to_vec(),
                "giftc-1.0.0",
                "server",
            )
            .with_host_noise(
                Some("/srv/ci-runner/workspace/gift".to_string()),
                Some(1_700_000_000_456),
                BTreeMap::new(),
            ),
        ];

        let mut windows_env = BTreeMap::new();
        windows_env.insert("USERNAME".to_string(), "alice".to_string());
        windows_env.insert(
            "TEMP".to_string(),
            concat!("Z", ":", "\\sandbox\\temp").to_string(),
        );

        let windows_build_reversed = vec![
            ReproBuildInput::new(
                concat!("Z", ":", "\\sandbox\\gift\\crates\\app\\src\\util.gf"),
                b"fn util() = 7".to_vec(),
                " giftc-1.0.0 ",
                "SERVER",
            )
            .with_host_noise(
                Some(concat!("z", ":", "\\sandbox\\gift\\").to_string()),
                Some(1_999_999_999_999),
                windows_env,
            ),
            ReproBuildInput::new(
                "./crates//app/./tmp/../src/main.gf",
                b"fn main() = 42".to_vec(),
                "giftc-1.0.0",
                "  Server  ",
            )
            .with_host_noise(None, None, BTreeMap::new()),
        ];

        let key_linux = compute_permutation_invariant_key(&linux_build);
        let key_windows = compute_permutation_invariant_key(&windows_build_reversed);
        assert_eq!(key_linux, key_windows);
    }

    #[test]
    fn key_changes_on_any_semantic_mutation_and_prevents_boundary_collision() {
        let base = vec![ReproBuildInput::new(
            "crates/a/lib.gf",
            b"bc".to_vec(),
            "giftc-1.0.0",
            "wasm",
        )];
        let base_key = compute_permutation_invariant_key(&base);

        let diff_bytes = vec![ReproBuildInput::new(
            "crates/a/lib.gf",
            b"bd".to_vec(),
            "giftc-1.0.0",
            "wasm",
        )];
        let diff_compiler = vec![ReproBuildInput::new(
            "crates/a/lib.gf",
            b"bc".to_vec(),
            "giftc-1.0.1",
            "wasm",
        )];
        let diff_profile = vec![ReproBuildInput::new(
            "crates/a/lib.gf",
            b"bc".to_vec(),
            "giftc-1.0.0",
            "embedded",
        )];
        let boundary_shift = vec![ReproBuildInput::new(
            "crates/a/lib.gfb",
            b"c".to_vec(),
            "giftc-1.0.0",
            "wasm",
        )];

        assert_ne!(base_key, compute_permutation_invariant_key(&diff_bytes));
        assert_ne!(base_key, compute_permutation_invariant_key(&diff_compiler));
        assert_ne!(base_key, compute_permutation_invariant_key(&diff_profile));
        assert_ne!(base_key, compute_permutation_invariant_key(&boundary_shift));
    }

    #[test]
    fn from_target_profile_matches_canonical_string_profile() {
        let typed = vec![ReproBuildInput::from_target_profile(
            "src/core.gf",
            b"design Core {}".to_vec(),
            "giftc-1.0.0",
            TargetProfile::Dst,
        )];
        let raw = vec![ReproBuildInput::new(
            "src/core.gf",
            b"design Core {}".to_vec(),
            "giftc-1.0.0",
            "dst",
        )];
        assert_eq!(
            compute_permutation_invariant_key(&typed),
            compute_permutation_invariant_key(&raw)
        );
    }

    #[test]
    fn lru_cache_evicts_least_recently_used_by_entry_count() {
        let mut cache = ContentAddressedArtifactCache::new(2, 1024);
        let k1 = compute_permutation_invariant_key(&[ReproBuildInput::new(
            "m1.gf",
            b"1".to_vec(),
            "giftc-1.0.0",
            "server",
        )]);
        let k2 = compute_permutation_invariant_key(&[ReproBuildInput::new(
            "m2.gf",
            b"2".to_vec(),
            "giftc-1.0.0",
            "server",
        )]);
        let k3 = compute_permutation_invariant_key(&[ReproBuildInput::new(
            "m3.gf",
            b"3".to_vec(),
            "giftc-1.0.0",
            "server",
        )]);

        assert!(cache.insert(k1, b"artifact-1".to_vec()));
        assert!(cache.insert(k2, b"artifact-2".to_vec()));
        // Touch k1 so k2 becomes least recently used.
        assert_eq!(cache.lookup(&k1), Some(b"artifact-1".as_slice()));
        assert!(cache.insert(k3, b"artifact-3".to_vec()));

        assert!(cache.contains_key(&k1));
        assert!(!cache.contains_key(&k2));
        assert!(cache.contains_key(&k3));
        assert_eq!(cache.lookup(&k2), None);

        let stats = cache.stats();
        assert_eq!(stats.entry_count, 2);
        assert_eq!(stats.hits, 1);
        assert_eq!(stats.misses, 1);
        assert_eq!(stats.evictions, 1);
    }

    #[test]
    fn lru_cache_enforces_byte_budget_and_rejects_oversized_artifact() {
        let mut cache = ContentAddressedArtifactCache::new(8, 10);
        let k1 = BuildKey([1u8; 32]);
        let k2 = BuildKey([2u8; 32]);
        let k3 = BuildKey([3u8; 32]);

        assert!(cache.insert(k1, vec![0xAA; 6]));
        assert_eq!(cache.current_bytes(), 6);

        assert!(cache.insert(k2, vec![0xBB; 6]));
        assert!(!cache.contains_key(&k1));
        assert!(cache.contains_key(&k2));
        assert_eq!(cache.current_bytes(), 6);

        // Oversized artifact (> max_bytes) must be rejected without evicting k2.
        assert!(!cache.insert(k3, vec![0xCC; 11]));
        assert!(cache.contains_key(&k2));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.current_bytes(), 6);
    }

    #[test]
    fn verify_cross_order_reproducibility_hits_cache_and_detects_divergence() {
        let [a, b, c] = sample_inputs();
        let order_a = vec![a.clone(), b.clone(), c.clone()];
        let order_b = vec![
            c.clone().with_host_noise(
                Some("/srv/build-node-9".to_string()),
                Some(123_456),
                BTreeMap::new(),
            ),
            a.clone(),
            b.clone(),
        ];

        let mut cache = ContentAddressedArtifactCache::with_max_entries(4);
        let uncached = cache
            .verify_cross_order_reproducibility(&order_a, &order_b)
            .expect("permuted inputs must yield identical build keys");
        assert!(!uncached.cache_hit);
        assert_eq!(uncached.input_count, 3);
        assert_eq!(uncached.artifact_digest_hex, None);

        assert!(cache.insert(uncached.canonical_key, b"compiled-binary-bytes".to_vec()));

        let cached = cache
            .verify_cross_order_reproducibility(&order_a, &order_b)
            .expect("cached artifact must verify bit-exact");
        assert!(cached.cache_hit);
        assert_eq!(cached.canonical_key, uncached.canonical_key);
        assert!(cached.artifact_digest_hex.is_some());

        let mut mutated = order_b;
        mutated[0].source_bytes.push(b'!');
        let err = cache
            .verify_cross_order_reproducibility(&order_a, &mutated)
            .expect_err("mutated source must trigger KeyDivergence");
        assert!(matches!(err, ReproducibilityError::KeyDivergence { .. }));
    }

    #[test]
    fn slsa_v1_provenance_and_rebuild_digest_consistency_gate() {
        let key = compute_permutation_invariant_key(&sample_inputs());
        let prov_a = SlsaProvenanceBinding::v1_0(
            "https://github.com/gift-lang/gift/.github/workflows/release.yml",
            "https://gift-lang.org/slsa/repro-build/v1",
            key,
            "server",
            "rustc-1.100.0",
        );
        let prov_b = prov_a.clone();

        let run_a = RebuildRunManifest::from_artifacts(
            "run-a",
            prov_a,
            &[
                ("bin/giftc", b"elf-payload-01"),
                ("lib/std.gfi", b"interface-table-01"),
            ],
        );
        let run_b = RebuildRunManifest::from_artifacts(
            "run-b",
            prov_b,
            &[
                ("./lib//std.gfi", b"interface-table-01"),
                ("bin/giftc", b"elf-payload-01"),
            ],
        );

        let report =
            verify_rebuild_digest_consistency(&run_a, &run_b).expect("rebuilds must converge");
        assert!(report.consistent);
        assert_eq!(report.slsa_spec_version, SLSA_SPEC_VERSION);
        assert_eq!(report.predicate_type, SLSA_PROVENANCE_PREDICATE_TYPE);
        assert_eq!(report.verified_artifact_count, 2);

        // Unversioned SLSA claim must be rejected fail-closed.
        let mut bad_ver = run_b.clone();
        bad_ver.provenance.spec_version = "SLSA L4".to_string();
        assert!(matches!(
            verify_rebuild_digest_consistency(&run_a, &bad_ver),
            Err(ReproducibilityError::UnsupportedSlsaSpecVersion { .. })
        ));

        // Wrong predicate URI must be rejected.
        let mut bad_pred = run_b.clone();
        bad_pred.provenance.predicate_type = "https://slsa.dev/provenance/v0.2".to_string();
        assert!(matches!(
            verify_rebuild_digest_consistency(&run_a, &bad_pred),
            Err(ReproducibilityError::InvalidProvenanceBinding { .. })
        ));

        // Divergent artifact digest must fail with RebuildDigestMismatch.
        let mut drifted = run_b.clone();
        if let Some(entry) = drifted.artifacts.get_mut("bin/giftc") {
            entry.blake3_hex = bytes_to_hex(&compute_artifact_digest(b"elf-payload-02"));
        }
        assert!(matches!(
            verify_rebuild_digest_consistency(&run_a, &drifted),
            Err(ReproducibilityError::RebuildDigestMismatch { .. })
        ));

        // Missing artifact in run B must fail with RebuildArtifactSetMismatch.
        let mut missing = run_b;
        missing.artifacts.remove("lib/std.gfi");
        assert!(matches!(
            verify_rebuild_digest_consistency(&run_a, &missing),
            Err(ReproducibilityError::RebuildArtifactSetMismatch { .. })
        ));
    }
}
