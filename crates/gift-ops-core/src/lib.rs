#![forbid(unsafe_code)]
//! Gift Day-2 Operations Core: MVS + `GFCAS2-Pkg` lockfile, 6-way DDC, GDPR PITR,
//! L2.5 extraction, SBOM generation, sysroot manifests, publish receipts, chaos,
//! telemetry export, and latency calibration.

pub mod ddc_audit;
pub mod mvs_pkg;
pub mod sre_ops;

pub use ddc_audit::{
    DdcObservation, DdcPath, DdcVerdict, extract_l25_lean4_obligation,
    verify_pitr_shred_tombstones, verify_six_way_ddc,
};
pub use mvs_pkg::{PackageSpec, PkgError, SemVer, compute_gfcas2_lock_digest, resolve_mvs};
pub use sre_ops::{
    CalibrationReport, ChaosScenarioOutcome, ChaosSummary, PitrReplayResult, PublishReceipt,
    SysrootManifest, TelemetryExport, TelemetryMetric, build_publish_receipt, compute_sysroot_key,
    generate_cyclonedx_json, generate_spdx_json, replay_pitr_scrub,
};
