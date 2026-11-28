// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

use gift_ops::OpsError;
use gift_ops::atomic_publish::{AtomicPublisher, PublishArtifact};
use gift_ops::control_plane_rt::{
    MetricsRegistry, ShutdownCoordinator, ShutdownPhase, SpanRecorder,
};
use gift_ops::pitr_gdpr::{GdprPitrEngine, MerkleLedger, PitrSnapshot};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

struct ChaosTempDir(PathBuf);
impl ChaosTempDir {
    fn new(tag: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let p = std::env::temp_dir().join(format!(
            "gift_ops_gate70_{tag}_{}_{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("mkdir");
        Self(p)
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for ChaosTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn gate70_atomic_publish_tamper_and_key_mismatch() {
    let tmp = ChaosTempDir::new("pub");
    let key = [0xA5u8; 32];
    let pub_ok = AtomicPublisher::new(tmp.path(), key);
    pub_ok
        .publish_batch(
            "rel-v28",
            &[PublishArtifact {
                relative_path: "bin/giftc".into(),
                bytes: b"ELF-v28".to_vec(),
            }],
        )
        .expect("publish");
    pub_ok.verify_published_root().expect("verify ok");

    let mut bad_key = key;
    bad_key[0] ^= 1;
    assert!(matches!(
        AtomicPublisher::new(tmp.path(), bad_key).verify_published_root(),
        Err(OpsError::ManifestSignatureMismatch { .. })
    ));

    fs::write(tmp.path().join("bin/giftc"), b"TAMPERED").expect("tamper");
    assert!(matches!(
        pub_ok.verify_published_root(),
        Err(OpsError::ArtifactHashMismatch { .. })
    ));
}

#[test]
fn gate70_sigterm_five_phase_drain_and_prometheus() {
    let coord = ShutdownCoordinator::new(Duration::from_millis(100));
    let metrics = MetricsRegistry::default();
    let rec = SpanRecorder::new("gift-ops-v28", "0.1.0");
    let text = metrics.render_prometheus(&coord);
    assert!(text.contains("# HELP gift_ops_ready"));
    assert!(text.contains("# TYPE gift_ops_ready gauge"));
    let report = coord.execute_ordered_drain(&rec, || {}, || {}, |_| {});
    assert!(report.clean);
    assert_eq!(report.exit_code, 0);
    assert_eq!(coord.phase(), ShutdownPhase::Terminated);
}

#[test]
fn gate70_gdpr_pitr_100_users_20_future_tombstones_and_merkle_tamper() {
    let snap_ts = 1_700_000_000_000u64;
    let target_ts = snap_ts + 60_000;
    let mut records = BTreeMap::new();
    for i in 0..100usize {
        records.insert(format!("user:{i:03}"), format!("pii-{i:03}").into_bytes());
    }
    let snap = PitrSnapshot {
        snapshot_id: "snap-100".into(),
        captured_at_unix_ms: snap_ts,
        records,
    };
    let mut ledger = MerkleLedger::new();
    let mut shredded = BTreeSet::new();
    for idx in 0..20usize {
        let uid = format!("user:{:03}", idx * 5);
        ledger.append_shred(
            format!("tomb-{idx:02}"),
            uid.clone(),
            target_ts + 10_000 + idx as u64,
            "GDPR Art.17",
        );
        shredded.insert(uid);
    }
    let root = ledger.merkle_root();
    let report =
        GdprPitrEngine::restore_point_in_time(&snap, &ledger, &root, target_ts).expect("restore");
    assert_eq!(report.restored_records.len(), 80);
    for uid in &shredded {
        assert!(
            !report.restored_records.contains_key(uid),
            "resurrected {uid}"
        );
    }
    // Tamper any single tombstone -> fail-closed
    let mut bad_ledger = ledger.clone();
    bad_ledger.tombstones[10].reason = "tampered".into();
    assert!(matches!(
        GdprPitrEngine::restore_point_in_time(&snap, &bad_ledger, &root, target_ts),
        Err(OpsError::LedgerVerificationFailed(_))
    ));
}
