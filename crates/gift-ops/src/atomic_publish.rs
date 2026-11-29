// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
use crate::repro_build_cache::{SLSA_PROVENANCE_PREDICATE_TYPE, SLSA_SPEC_VERSION};
use crate::{OpsError, OpsResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Maximum single file size (16 MiB) permitted during bounded reads to prevent OOM.
pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

fn default_slsa_spec_version() -> String {
    SLSA_SPEC_VERSION.to_string()
}

fn default_slsa_predicate_type() -> String {
    SLSA_PROVENANCE_PREDICATE_TYPE.to_string()
}

/// A single artifact staged for publication.
#[derive(Debug, Clone)]
pub struct PublishArtifact {
    /// Canonical POSIX path relative to the publish root (`..` and absolute paths are forbidden).
    pub relative_path: String,
    pub bytes: Vec<u8>,
}

/// Digest entry recorded in the manifest for a single published file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManifestEntry {
    pub blake3: String,
    pub size_bytes: u64,
}

/// Unsigned manifest payload (`BTreeMap` guarantees deterministic lexicographical key serialization)
/// bound explicitly to the named SLSA specification version (`SLSA v1.0`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishManifestPayload {
    pub schema_version: String,
    #[serde(default = "default_slsa_spec_version")]
    pub slsa_spec_version: String,
    #[serde(default = "default_slsa_predicate_type")]
    pub slsa_predicate_type: String,
    pub release_id: String,
    pub entries: BTreeMap<String, ManifestEntry>,
}

/// Complete publish manifest signed with a BLAKE3 keyed MAC.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedPublishManifest {
    pub payload: PublishManifestPayload,
    pub signature_blake3_mac: String,
}

/// Consistency report emitted when two independent publish manifests agree bit-for-bit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublishRebuildConsistency {
    pub slsa_spec_version: String,
    pub slsa_predicate_type: String,
    pub release_a: String,
    pub release_b: String,
    pub verified_entries: usize,
}

/// Atomic filesystem publisher (same-filesystem temp file -> `sync_all` -> `rename` -> directory `fsync` -> BLAKE3 manifest signing).
pub struct AtomicPublisher {
    publish_root: PathBuf,
    signing_key: [u8; 32],
}

impl std::fmt::Debug for AtomicPublisher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AtomicPublisher")
            .field("publish_root", &self.publish_root)
            .field("signing_key", &"[REDACTED]")
            .finish()
    }
}

impl Drop for AtomicPublisher {
    fn drop(&mut self) {
        for b in &mut self.signing_key {
            *b = core::hint::black_box(0_u8);
            let _ = core::hint::black_box(*b);
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}

impl AtomicPublisher {
    pub const MANIFEST_FILENAME: &'static str = "PUBLISH_MANIFEST.json";

    pub fn new(publish_root: impl Into<PathBuf>, signing_key: [u8; 32]) -> Self {
        Self {
            publish_root: publish_root.into(),
            signing_key,
        }
    }

    /// Atomically publishes a batch of artifacts and writes `PUBLISH_MANIFEST.json` atomically.
    pub fn publish_batch(
        &self,
        release_id: impl Into<String>,
        artifacts: &[PublishArtifact],
    ) -> OpsResult<SignedPublishManifest> {
        reject_symlink_target(&self.publish_root)?;
        fs::create_dir_all(&self.publish_root).map_err(|source| OpsError::Io {
            context: format!(
                "create publish root directory {}",
                self.publish_root.display()
            ),
            source,
        })?;

        let mut entries = BTreeMap::new();

        for artifact in artifacts {
            let rel = validate_relative_path(&artifact.relative_path)?;
            reject_symlink_chain(&self.publish_root, &rel)?;
            let target_path = self.publish_root.join(&rel);
            atomic_write_file(&target_path, &artifact.bytes)?;

            let hash = blake3::hash(&artifact.bytes).to_hex().to_string();
            entries.insert(
                artifact.relative_path.clone(),
                ManifestEntry {
                    blake3: hash,
                    size_bytes: artifact.bytes.len() as u64,
                },
            );
        }

        let payload = PublishManifestPayload {
            schema_version: "gift.atomic-publish.v1".to_string(),
            slsa_spec_version: SLSA_SPEC_VERSION.to_string(),
            slsa_predicate_type: SLSA_PROVENANCE_PREDICATE_TYPE.to_string(),
            release_id: release_id.into(),
            entries,
        };

        let signature_blake3_mac = sign_payload(&self.signing_key, &payload)?;
        let signed = SignedPublishManifest {
            payload,
            signature_blake3_mac,
        };

        let manifest_bytes = serde_json::to_vec_pretty(&signed)?;
        let manifest_path = self.publish_root.join(Self::MANIFEST_FILENAME);
        atomic_write_file(&manifest_path, &manifest_bytes)?;

        Ok(signed)
    }

    /// Verifies the on-disk `PUBLISH_MANIFEST.json` signature, SLSA v1.0 specification binding,
    /// and the BLAKE3 digest of every published file.
    pub fn verify_published_root(&self) -> OpsResult<SignedPublishManifest> {
        let manifest_path = self.publish_root.join(Self::MANIFEST_FILENAME);
        reject_symlink_target(&manifest_path)?;
        let raw = read_bounded_bytes(&manifest_path, "read publish manifest")?;
        let signed: SignedPublishManifest = serde_json::from_slice(&raw)?;

        validate_manifest_slsa_binding(&signed.payload)?;

        let expected_sig = sign_payload(&self.signing_key, &signed.payload)?;
        let expected_hash = blake3::Hash::from_hex(&expected_sig).map_err(|_| {
            OpsError::ManifestSignatureMismatch {
                manifest_path: manifest_path.clone(),
                reason: "internal_mac_format_error",
            }
        })?;
        let actual_hash = blake3::Hash::from_hex(&signed.signature_blake3_mac).map_err(|_| {
            OpsError::ManifestSignatureMismatch {
                manifest_path: manifest_path.clone(),
                reason: "malformed_signature_hex",
            }
        })?;

        // `blake3::Hash::eq` uses constant-time comparison; never echo expected_sig (prevents MAC oracle).
        if expected_hash != actual_hash {
            return Err(OpsError::ManifestSignatureMismatch {
                manifest_path: manifest_path.clone(),
                reason: "digest_mismatch",
            });
        }

        for (rel_str, entry) in &signed.payload.entries {
            let rel = validate_relative_path(rel_str)?;
            reject_symlink_chain(&self.publish_root, &rel)?;
            let target_path = self.publish_root.join(rel);
            let disk_bytes = read_bounded_bytes(&target_path, "read artifact for verification")?;
            let actual_blake3 = blake3::hash(&disk_bytes).to_hex().to_string();
            if disk_bytes.len() as u64 != entry.size_bytes || actual_blake3 != entry.blake3 {
                return Err(OpsError::ArtifactHashMismatch {
                    path: rel_str.clone(),
                    expected: entry.blake3.clone(),
                    actual: actual_blake3,
                });
            }
        }

        Ok(signed)
    }
}

/// Validates that a publish manifest payload explicitly binds `SLSA v1.0` and
/// `https://slsa.dev/provenance/v1`.
pub fn validate_manifest_slsa_binding(payload: &PublishManifestPayload) -> OpsResult<()> {
    if payload.slsa_spec_version != SLSA_SPEC_VERSION {
        return Err(OpsError::PolicyViolation(format!(
            "unsupported SLSA provenance spec version '{}': expected '{}'",
            payload.slsa_spec_version, SLSA_SPEC_VERSION
        )));
    }
    if payload.slsa_predicate_type != SLSA_PROVENANCE_PREDICATE_TYPE {
        return Err(OpsError::PolicyViolation(format!(
            "unsupported SLSA provenance predicate type '{}': expected '{}'",
            payload.slsa_predicate_type, SLSA_PROVENANCE_PREDICATE_TYPE
        )));
    }
    Ok(())
}

/// Verifies that two independently published manifests bind `SLSA v1.0` and record
/// bit-identical BLAKE3 digests and byte sizes for every published artifact.
pub fn verify_publish_rebuild_consistency(
    manifest_a: &SignedPublishManifest,
    manifest_b: &SignedPublishManifest,
) -> OpsResult<PublishRebuildConsistency> {
    validate_manifest_slsa_binding(&manifest_a.payload)?;
    validate_manifest_slsa_binding(&manifest_b.payload)?;

    for path in manifest_a.payload.entries.keys() {
        if !manifest_b.payload.entries.contains_key(path) {
            return Err(OpsError::PolicyViolation(format!(
                "rebuild manifest divergence: artifact '{path}' present only in run A"
            )));
        }
    }
    for path in manifest_b.payload.entries.keys() {
        if !manifest_a.payload.entries.contains_key(path) {
            return Err(OpsError::PolicyViolation(format!(
                "rebuild manifest divergence: artifact '{path}' present only in run B"
            )));
        }
    }

    for (path, entry_a) in &manifest_a.payload.entries {
        let Some(entry_b) = manifest_b.payload.entries.get(path) else {
            return Err(OpsError::PolicyViolation(format!(
                "rebuild manifest divergence: missing artifact '{path}' in run B"
            )));
        };
        let hash_a = blake3::Hash::from_hex(&entry_a.blake3).map_err(|_| {
            OpsError::PolicyViolation(format!(
                "malformed BLAKE3 hex digest in run A for artifact '{path}'"
            ))
        })?;
        let hash_b = blake3::Hash::from_hex(&entry_b.blake3).map_err(|_| {
            OpsError::PolicyViolation(format!(
                "malformed BLAKE3 hex digest in run B for artifact '{path}'"
            ))
        })?;
        if entry_a.size_bytes != entry_b.size_bytes || hash_a != hash_b {
            return Err(OpsError::ArtifactHashMismatch {
                path: path.clone(),
                expected: entry_a.blake3.clone(),
                actual: entry_b.blake3.clone(),
            });
        }
    }

    Ok(PublishRebuildConsistency {
        slsa_spec_version: SLSA_SPEC_VERSION.to_string(),
        slsa_predicate_type: SLSA_PROVENANCE_PREDICATE_TYPE.to_string(),
        release_a: manifest_a.payload.release_id.clone(),
        release_b: manifest_b.payload.release_id.clone(),
        verified_entries: manifest_a.payload.entries.len(),
    })
}

/// Same-filesystem atomic write primitive:
/// 1. Create a unique temporary file in the target directory (avoids cross-mount `EXDEV`)
/// 2. Write all bytes and call `File::sync_all()` to flush data and metadata
/// 3. Atomically overwrite the target path with `fs::rename`
/// 4. Call `fsync` on the parent directory to persist the directory entry update
pub fn atomic_write_file(target_path: &Path, bytes: &[u8]) -> OpsResult<()> {
    if target_path
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(OpsError::InvalidRelativePath(target_path.to_path_buf()));
    }
    let parent = target_path
        .parent()
        .ok_or_else(|| OpsError::InvalidRelativePath(target_path.to_path_buf()))?;
    reject_symlink_target(parent)?;
    reject_symlink_target(target_path)?;
    fs::create_dir_all(parent).map_err(|source| OpsError::Io {
        context: format!("create parent directory {}", parent.display()),
        source,
    })?;

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let tmp_name = format!(".gift-pub-{pid}-{seq}.tmp");
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> OpsResult<()> {
        let mut tmp_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|source| OpsError::Io {
                context: format!("create same-filesystem temp file {}", tmp_path.display()),
                source,
            })?;

        tmp_file.write_all(bytes).map_err(|source| OpsError::Io {
            context: format!("write temp file {}", tmp_path.display()),
            source,
        })?;

        tmp_file.sync_all().map_err(|source| OpsError::Io {
            context: format!("fsync temp file {}", tmp_path.display()),
            source,
        })?;

        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(source) = fs::rename(&tmp_path, target_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(OpsError::Io {
            context: format!(
                "atomic rename {} -> {}",
                tmp_path.display(),
                target_path.display()
            ),
            source,
        });
    }

    fsync_dir(parent)?;
    Ok(())
}

fn sign_payload(signing_key: &[u8; 32], payload: &PublishManifestPayload) -> OpsResult<String> {
    let canonical = serde_json::to_vec(payload)?;
    Ok(blake3::keyed_hash(signing_key, &canonical)
        .to_hex()
        .to_string())
}

fn validate_relative_path(raw: &str) -> OpsResult<PathBuf> {
    if raw.is_empty() || raw.contains('\\') || raw.starts_with('/') {
        return Err(OpsError::InvalidRelativePath(PathBuf::from(raw)));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return Err(OpsError::InvalidRelativePath(path.to_path_buf()));
    }
    let mut has_normal = false;
    for comp in path.components() {
        match comp {
            Component::Normal(seg) if !seg.is_empty() => has_normal = true,
            _ => return Err(OpsError::InvalidRelativePath(path.to_path_buf())),
        }
    }
    if !has_normal {
        return Err(OpsError::InvalidRelativePath(path.to_path_buf()));
    }
    Ok(path.to_path_buf())
}

fn reject_symlink_target(path: &Path) -> OpsResult<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(OpsError::PolicyViolation(format!(
            "refused to overwrite or traverse symlink path: {}",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(OpsError::Io {
            context: format!("inspect path metadata {}", path.display()),
            source,
        }),
    }
}

fn reject_symlink_chain(root: &Path, rel: &Path) -> OpsResult<()> {
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        reject_symlink_target(&cur)?;
    }
    Ok(())
}

fn read_bounded_bytes(path: &Path, context: &str) -> OpsResult<Vec<u8>> {
    let file = File::open(path).map_err(|source| OpsError::Io {
        context: format!("{context} {}", path.display()),
        source,
    })?;
    let mut bytes = Vec::new();
    file.take((MAX_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|source| OpsError::Io {
            context: format!("{context} {}", path.display()),
            source,
        })?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(OpsError::PolicyViolation(format!(
            "file {} exceeds maximum read limit of {} bytes",
            path.display(),
            MAX_FILE_BYTES
        )));
    }
    Ok(bytes)
}

#[cfg(unix)]
fn fsync_dir(dir: &Path) -> OpsResult<()> {
    let dir_file = File::open(dir).map_err(|source| OpsError::Io {
        context: format!("open parent directory for fsync {}", dir.display()),
        source,
    })?;
    dir_file.sync_all().map_err(|source| OpsError::Io {
        context: format!("fsync parent directory {}", dir.display()),
        source,
    })
}

#[cfg(not(unix))]
fn fsync_dir(_dir: &Path) -> OpsResult<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestTempDir as TempDir;

    #[test]
    fn atomic_publish_and_verify_roundtrip() {
        let tmp = TempDir::new().expect("tempdir");
        let key = [0x42u8; 32];
        let publisher = AtomicPublisher::new(tmp.path(), key);

        let manifest = publisher
            .publish_batch(
                "rel-2026-11-26",
                &[
                    PublishArtifact {
                        relative_path: "bin/gift-ctl".to_string(),
                        bytes: b"ELF-mock-binary-v1".to_vec(),
                    },
                    PublishArtifact {
                        relative_path: "config/routes.json".to_string(),
                        bytes: br#"{"routes":["/livez","/readyz"]}"#.to_vec(),
                    },
                ],
            )
            .expect("publish ok");

        assert_eq!(manifest.payload.entries.len(), 2);
        assert_eq!(manifest.payload.slsa_spec_version, SLSA_SPEC_VERSION);
        assert_eq!(
            manifest.payload.slsa_predicate_type,
            SLSA_PROVENANCE_PREDICATE_TYPE
        );
        let verified = publisher.verify_published_root().expect("verify ok");
        assert_eq!(manifest, verified);
    }

    #[test]
    fn detects_post_publish_tampering_and_path_traversal() {
        let tmp = TempDir::new().expect("tempdir");
        let key = [0x11u8; 32];
        let publisher = AtomicPublisher::new(tmp.path(), key);

        // Block path traversal.
        let err = publisher
            .publish_batch(
                "rel-bad",
                &[PublishArtifact {
                    relative_path: "../escape.txt".to_string(),
                    bytes: b"boom".to_vec(),
                }],
            )
            .unwrap_err();
        assert!(matches!(err, OpsError::InvalidRelativePath(_)));

        // Tamper with an on-disk file after a valid publish.
        publisher
            .publish_batch(
                "rel-ok",
                &[PublishArtifact {
                    relative_path: "state.json".to_string(),
                    bytes: b"clean".to_vec(),
                }],
            )
            .expect("publish ok");
        fs::write(tmp.path().join("state.json"), b"tampered").expect("tamper");

        let verify_err = publisher.verify_published_root().unwrap_err();
        assert!(matches!(verify_err, OpsError::ArtifactHashMismatch { .. }));
    }

    #[test]
    fn verify_publish_rebuild_consistency_enforces_slsa_v1_and_digest_equality() {
        let tmp_a = TempDir::new().expect("tempdir a");
        let tmp_b = TempDir::new().expect("tempdir b");
        let pub_a = AtomicPublisher::new(tmp_a.path(), [0x21u8; 32]);
        let pub_b = AtomicPublisher::new(tmp_b.path(), [0x22u8; 32]);

        let artifacts = [
            PublishArtifact {
                relative_path: "bin/giftc".to_string(),
                bytes: b"deterministic-binary-bytes".to_vec(),
            },
            PublishArtifact {
                relative_path: "checksums/sha256.txt".to_string(),
                bytes: b"sha256-digest-table".to_vec(),
            },
        ];

        let manifest_a = pub_a
            .publish_batch("rebuild-run-a", &artifacts)
            .expect("publish a");
        let manifest_b = pub_b
            .publish_batch("rebuild-run-b", &artifacts)
            .expect("publish b");

        let report = verify_publish_rebuild_consistency(&manifest_a, &manifest_b)
            .expect("identical dual publish must converge");
        assert_eq!(report.slsa_spec_version, SLSA_SPEC_VERSION);
        assert_eq!(report.slsa_predicate_type, SLSA_PROVENANCE_PREDICATE_TYPE);
        assert_eq!(report.verified_entries, 2);

        // Reject unversioned / non-SLSA v1.0 provenance wording.
        let mut unversioned = manifest_b.clone();
        unversioned.payload.slsa_spec_version = "SLSA L4".to_string();
        let ver_err = verify_publish_rebuild_consistency(&manifest_a, &unversioned).unwrap_err();
        assert!(matches!(ver_err, OpsError::PolicyViolation(_)));

        // Reject divergent artifact bytes.
        let mut drifted = manifest_b;
        if let Some(entry) = drifted.payload.entries.get_mut("bin/giftc") {
            entry.blake3 = blake3::hash(b"drifted-binary-bytes").to_hex().to_string();
        }
        let drift_err = verify_publish_rebuild_consistency(&manifest_a, &drifted).unwrap_err();
        assert!(matches!(drift_err, OpsError::ArtifactHashMismatch { .. }));
    }
}
