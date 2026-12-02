#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Gift Day-2 Operations Core (`gift-ops-core`, `#![forbid(unsafe_code)]`).
//!
//! Provides MVS + `GFCAS2-Pkg` lockfile resolution ([`mvs_pkg`]), 6-way DDC audit and
//! T0 constant-parity obligation extraction ([`ddc_audit`]), GDPR PITR tombstones,
//! SBOM (`CycloneDX`/`SPDX`) generation, sysroot manifests, publish receipts ([`sre_ops`]),
//! Prometheus `/metrics` + Kubernetes `/livez`/`/readyz` probes ([`health_metrics`]),
//! `GFTREC01` tamper-evident flight recorder ([`flight_recorder`]), and `gift-ops doctor`
//! self-diagnostics ([`doctor`]). Failures surface via [`PkgError`] and [`FlightRecordError`].

pub mod ddc_audit;
pub mod doctor;
pub mod flight_recorder;
pub mod health_metrics;
pub mod mvs_pkg;
pub mod sre_ops;

pub use ddc_audit::{
    DdcObservation, DdcPath, DdcVerdict, extract_l25_lean4_obligation,
    verify_pitr_shred_tombstones, verify_six_way_ddc,
};
pub use doctor::{DoctorCheck, DoctorReport, TcbPosture, run_doctor_self_check};
pub use flight_recorder::{
    DecodedFlightFrame, FlightRecordError, FlightRecordFrame, FlightRecorderBuilder, FrameKind,
    GFTREC01_CHECKSUM_LEN, GFTREC01_HEADER_LEN, GFTREC01_MAGIC, GFTREC01_MIN_FRAME_LEN,
    GFTREC01_VERSION, MAX_FRAME_PAYLOAD_BYTES, decode_frame, decode_stream, encode_frame,
    encode_stream,
};
pub use health_metrics::{
    HealthProbeState, LATENCY_BUCKET_BOUNDS_NS, ProbeResponse, RecoveryGate, ShutdownPhase,
    SreMetricsRegistry,
};
pub use mvs_pkg::{PackageSpec, PkgError, SemVer, compute_gfcas2_lock_digest, resolve_mvs};
pub use sre_ops::{
    CalibrationReport, ChaosScenarioOutcome, ChaosSummary, PitrReplayResult, PublishReceipt,
    SysrootManifest, TelemetryExport, TelemetryMetric, build_publish_receipt, compute_sysroot_key,
    generate_cyclonedx_json, generate_spdx_json, replay_pitr_scrub,
};
