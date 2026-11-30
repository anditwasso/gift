#![forbid(unsafe_code)]
//! Gift Day-2 Operations Core: MVS + `GFCAS2-Pkg` lockfile, 6-way DDC, GDPR PITR, and L2.5 extraction.

pub mod ddc_audit;
pub mod mvs_pkg;

pub use ddc_audit::{DdcObservation, DdcPath, DdcVerdict, extract_l25_lean4_obligation, verify_pitr_shred_tombstones, verify_six_way_ddc};
pub use mvs_pkg::{PackageSpec, PkgError, SemVer, compute_gfcas2_lock_digest, resolve_mvs};
