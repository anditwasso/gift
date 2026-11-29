// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M5)

//! Bit-for-Bit Reproducible Builds Verifier (SHA-256 Determinism Theorem) &
//! Binary Wire Contract Tamper-Detection Fuzzer for the 6-Stage Single-Spine
//! Gift v1.0 Compiler.
//!
//! Mechanically verifies that compiling any multi-file `.gift` workspace
//! (including 5-module Diamond DAGs where `left` and `right` are independent
//! sibling modules) across arbitrary input `Vec<SourceFile>` permutations
//! (original, reversed, rotated, and `SplitMix64` Fisher-Yates shuffles) and
//! repeated compilations produces **100% bit-identical SHA-256 digests** across
//! every emitted target artifact:
//!
//!   Stage 1-6A Workspace Spine (`compile_workspace_spine`):
//!    `topo_order`, Rust-0 `lib.rs`, and `Cargo.toml`
//!
//!   Multi-Target Emitter (`emit_spine_multitarget_workspace`):
//!    `wasm32-wasip2` WIT, `#![no_std]` `no_std_rs`, OpenAPI 3.1 JSON,
//!    Protobuf v3, TypeScript `.d.ts`, Python `.pyi`, and multi-target Rust-0
//!
//!   Binary Wire Bundle Emitter (`build_and_package_wire_bundle`):
//!    `GFTSPAN1`, `GFI1`, and `GFC1` binary wire envelopes (with round-trip verification)
//!
//!   Binary Wire Contract Tamper-Detection & Corruption Fuzzer
//!    (`run_wire_bundle_tamper_detection_fuzzer`):
//!    Deterministic byte-level corruption across `GFTSPAN1`, `GFI1`, and `GFC1`
//!    proving 100% rejection (`false_accepts == 0`) with zero panics.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + existing `gift-v1-frontend` modules (standard FIPS 180-4 SHA-256
//!   via [`gift_v1_frontend::workspace_manifest::compute_deterministic_digest`])
//!
//!   Strictly deterministic `BTreeMap` / `BTreeSet` collections only
//!
//!   Rust 2024 edition compliant

const WIRE_MAGIC_GFC1: &str = "GFC1";
const WIRE_MAGIC_GFI1: &str = "GFI1";
const WIRE_MAGIC_GFTSPAN1: &str = "GFTSPAN1";
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::{Deserialize, Serialize};

use crate::combinatorial_fuzzer::SplitMix64;
use gift_v1_frontend::spine_multitarget_emitter::emit_spine_multitarget_workspace;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::spine_wire_bundle_emitter::build_and_package_wire_bundle;
use gift_v1_frontend::spine_workspace_compiler::compile_workspace_spine;
use crate::spine_workspace_fuzzer::generate_diamond_workspace_case;
use gift_v1_frontend::wire_contracts::{decode_gfc1_envelope, decode_gfi1, decode_gftspan1};
use gift_v1_frontend::workspace_manifest::compute_deterministic_digest;

/// Number of individual emitted artifact SHA-256 digests compared per permutation.
pub const ARTIFACTS_PER_PERMUTATION: usize = 13;

/// Summary report proving bit-for-bit SHA-256 build reproducibility across
/// multi-file `.gift` workspaces and input file-order permutations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReproDeterminismReport {
    pub workspaces_tested: usize,
    pub permutations_per_workspace: usize,
    pub total_artifact_hashes_compared: usize,
    pub sha256_drift_incidents: usize,
    pub canonical_digest_hex: String,
    pub bit_exact_reproducible: bool,
    pub failures: Vec<String>,
}

/// Complete per-compilation SHA-256 digest manifest covering every emitted
/// artifact across the workspace compiler, multi-target emitter, and binary
/// wire bundle packager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDigestManifest {
    pub topo_order_sha256: String,
    pub workspace_lib_rs_sha256: String,
    pub workspace_cargo_toml_sha256: String,
    pub multitarget_lib_rs_sha256: String,
    pub multitarget_cargo_toml_sha256: String,
    pub wasm_wit_sha256: String,
    pub no_std_rs_sha256: String,
    pub openapi_json_sha256: String,
    pub protobuf_proto_sha256: String,
    pub typescript_dts_sha256: String,
    pub python_pyi_sha256: String,
    pub gftspan1_sha256: String,
    pub gfi1_gfc1_sha256: String,
    pub combined_sha256: String,
}

impl ArtifactDigestManifest {
    /// Returns all 13 labeled individual artifact digests in canonical order.
    pub fn labeled_digests(&self) -> [(&'static str, &str); ARTIFACTS_PER_PERMUTATION] {
        [
            ("topo_order", self.topo_order_sha256.as_str()),
            ("workspace_lib_rs", self.workspace_lib_rs_sha256.as_str()),
            (
                "workspace_cargo_toml",
                self.workspace_cargo_toml_sha256.as_str(),
            ),
            (
                "multitarget_lib_rs",
                self.multitarget_lib_rs_sha256.as_str(),
            ),
            (
                "multitarget_cargo_toml",
                self.multitarget_cargo_toml_sha256.as_str(),
            ),
            ("wasm_wit", self.wasm_wit_sha256.as_str()),
            ("no_std_rs", self.no_std_rs_sha256.as_str()),
            ("openapi_json", self.openapi_json_sha256.as_str()),
            ("protobuf_proto", self.protobuf_proto_sha256.as_str()),
            ("typescript_dts", self.typescript_dts_sha256.as_str()),
            ("python_pyi", self.python_pyi_sha256.as_str()),
            ("gftspan1", self.gftspan1_sha256.as_str()),
            ("gfi1_gfc1", self.gfi1_gfc1_sha256.as_str()),
        ]
    }
}

/// Summary report produced by [`run_wire_bundle_tamper_detection_fuzzer`],
/// proving 100% tamper detection (`false_accepts == 0`) with zero panics across
/// `GFTSPAN1`, `GFI1`, and `GFC1` binary wire payloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireTamperFuzzReport {
    pub bundles_tested: usize,
    pub corruptions_injected: usize,
    pub corruptions_detected: usize,
    pub false_accepts: usize,
}

/// Computes a standard FIPS 180-4 SHA-256 digest and returns its lowercase
/// 64-character hexadecimal encoding.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let prefixed = compute_deterministic_digest(bytes);
    prefixed
        .strip_prefix("sha256:")
        .unwrap_or(prefixed.as_str())
        .to_string()
}

/// Extracts the canonical module identifier for a [`SourceFile`], matching
/// Stage 1-2 module name resolution (`module a.b.c;` or file stem fallback).
fn extract_module_name(file: &SourceFile) -> String {
    for raw_line in file.content.lines() {
        let trimmed = raw_line.trim();
        if let Some(rest) = trimmed.strip_prefix("module ") {
            let mod_path = rest.trim().trim_end_matches(';').trim();
            if !mod_path.is_empty() {
                return mod_path.to_string();
            }
        }
    }

    let filename = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(file.path.as_str());
    let stem = filename.strip_suffix(".gift").unwrap_or(filename).trim();
    if stem.is_empty() {
        "main".to_string()
    } else {
        stem.to_string()
    }
}

/// Assembles a single canonical `.gift` source module from `files` ordered
/// strictly by the `topo_order` emitted by `compile_workspace_spine`.
///
/// Any drift in `topo_order` across permutations directly alters the assembled
/// module order and therefore surfaces as a SHA-256 drift incident.
fn assemble_topological_single_module(files: &[SourceFile], topo_order: &[String]) -> String {
    let mut by_module: BTreeMap<String, &SourceFile> = BTreeMap::new();
    for file in files {
        by_module.insert(extract_module_name(file), file);
    }

    let mut std_uses: BTreeSet<String> = BTreeSet::new();
    let mut body_sections: Vec<String> = Vec::with_capacity(topo_order.len());

    for mod_name in topo_order {
        let Some(file) = by_module.get(mod_name) else {
            continue;
        };
        let mut section = String::new();
        for line in file.content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("module ") && trimmed.ends_with(';') {
                continue;
            }
            if trimmed.starts_with("use ") && trimmed.ends_with(';') {
                if trimmed.starts_with("use std.") {
                    std_uses.insert(trimmed.to_string());
                }
                continue;
            }
            section.push_str(line);
            section.push('\n');
        }
        body_sections.push(section);
    }

    let mut merged = String::from("module repro.merged;\n\n");
    for std_use in &std_uses {
        merged.push_str(std_use);
        merged.push('\n');
    }
    if !std_uses.is_empty() {
        merged.push('\n');
    }
    for section in &body_sections {
        merged.push_str(section);
        merged.push('\n');
    }
    merged
}

/// Compiles a single permutation of `files` through:
///
///
///   `compile_workspace_spine` (Rust-0 `lib.rs` + `Cargo.toml` + `topo_order`),
///
///   `emit_spine_multitarget_workspace` (`wasm32-wasip2` WIT, `#![no_std]`
///    `no_std_rs`, OpenAPI 3.1 JSON, Protobuf v3, TypeScript `.d.ts`, Python `.pyi`),
///
///   `build_and_package_wire_bundle` (`GFTSPAN1`, `GFI1`, `GFC1` binary wire envelopes),
/// and returns the complete [`ArtifactDigestManifest`].
pub fn compile_and_hash_workspace_permutation(
    crate_name: &str,
    files: &[SourceFile],
) -> Result<ArtifactDigestManifest, String> {
    // 1. Whole-program workspace compilation (Stages 0..6A).
    let compiled = compile_workspace_spine(crate_name, files).map_err(|diags| {
        let joined: Vec<String> = diags
            .iter()
            .map(|d| format!("[{}] {}", d.code, d.message))
            .collect();
        format!("compile_workspace_spine failed: {}", joined.join("; "))
    })?;

    let topo_joined = compiled.topo_order.join("\n");
    let topo_order_sha256 = sha256_hex(topo_joined.as_bytes());
    let workspace_lib_rs_sha256 = sha256_hex(compiled.rust_artifact.lib_rs.as_bytes());
    let workspace_cargo_toml_sha256 = sha256_hex(compiled.rust_artifact.cargo_toml.as_bytes());

    // Canonical single-module assembly driven strictly by `compiled.topo_order`.
    let merged_source = assemble_topological_single_module(files, &compiled.topo_order);
    let merged_file = SourceFile {
        path: "src/workspace_merged.gift".to_string(),
        content: merged_source.clone(),
    };

    // 2. Multi-target emission (direct on multi-file slice when per-module self-contained;
    //    falls back to topo-ordered merged SourceFile for cross-module type/fn DAGs).
    let multitarget = match emit_spine_multitarget_workspace(crate_name, files) {
        Ok(bundle) => bundle,
        Err(_) => {
            emit_spine_multitarget_workspace(crate_name, &[merged_file]).map_err(|diags| {
                let joined: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                format!(
                    "emit_spine_multitarget_workspace failed: {}",
                    joined.join("; ")
                )
            })?
        }
    };

    let multitarget_lib_rs_sha256 = sha256_hex(multitarget.rust0_artifact.lib_rs.as_bytes());
    let multitarget_cargo_toml_sha256 =
        sha256_hex(multitarget.rust0_artifact.cargo_toml.as_bytes());
    let wasm_wit_sha256 = sha256_hex(multitarget.wasm_wit.as_bytes());
    let no_std_rs_sha256 = sha256_hex(multitarget.no_std_rs.as_bytes());
    let openapi_json_sha256 = sha256_hex(multitarget.openapi_json.as_bytes());
    let protobuf_proto_sha256 = sha256_hex(multitarget.protobuf_proto.as_bytes());
    let typescript_dts_sha256 = sha256_hex(multitarget.typescript_dts.as_bytes());
    let python_pyi_sha256 = sha256_hex(multitarget.python_pyi.as_bytes());

    // 3. Binary wire bundle emission (`GFTSPAN1`, `GFI1`, `GFC1`) with round-trip verification.
    let wire_bundle =
        build_and_package_wire_bundle(crate_name, "workspace_merged.gift", &merged_source)
            .map_err(|diags| {
                let joined: Vec<String> = diags
                    .iter()
                    .map(|d| format!("[{}] {}", d.code, d.message))
                    .collect();
                format!(
                    "build_and_package_wire_bundle failed: {}",
                    joined.join("; ")
                )
            })?;

    if !wire_bundle.roundtrip_verified || !wire_bundle.verify_roundtrip() {
        return Err("wire bundle round-trip verification returned false".to_string());
    }

    let gftspan1_sha256 = sha256_hex(&wire_bundle.gftspan1_bytes);
    let mut gfi1_gfc1_buf =
        Vec::with_capacity(wire_bundle.gfi1_bytes.len() + wire_bundle.gfc1_bytes.len() + 16);
    gfi1_gfc1_buf.extend_from_slice(&(wire_bundle.gfi1_bytes.len() as u64).to_be_bytes());
    gfi1_gfc1_buf.extend_from_slice(&wire_bundle.gfi1_bytes);
    gfi1_gfc1_buf.extend_from_slice(&(wire_bundle.gfc1_bytes.len() as u64).to_be_bytes());
    gfi1_gfc1_buf.extend_from_slice(&wire_bundle.gfc1_bytes);
    let gfi1_gfc1_sha256 = sha256_hex(&gfi1_gfc1_buf);

    let mut manifest = ArtifactDigestManifest {
        topo_order_sha256,
        workspace_lib_rs_sha256,
        workspace_cargo_toml_sha256,
        multitarget_lib_rs_sha256,
        multitarget_cargo_toml_sha256,
        wasm_wit_sha256,
        no_std_rs_sha256,
        openapi_json_sha256,
        protobuf_proto_sha256,
        typescript_dts_sha256,
        python_pyi_sha256,
        gftspan1_sha256,
        gfi1_gfc1_sha256,
        combined_sha256: String::new(),
    };

    let mut combined_preimage = String::new();
    for (label, digest) in manifest.labeled_digests() {
        let _ = writeln!(combined_preimage, "{label}={digest}");
    }
    let _ = writeln!(
        combined_preimage,
        "max_stack_bytes_ptr4={}",
        multitarget.max_stack_bytes_ptr4
    );
    manifest.combined_sha256 = sha256_hex(combined_preimage.as_bytes());

    Ok(manifest)
}

/// Generates a deterministic permutation of `files` for index `perm_idx`:
///
///   `0`: original order
///
///   `1`: reversed order
///
///   `2`: rotated left by 1
///
///   `3`: rotated right by 1 (and sibling swap when `len >= 4`)
///
///   `4+`: deterministic `SplitMix64` Fisher-Yates shuffle
pub fn permute_source_files(
    files: &[SourceFile],
    perm_idx: usize,
    rng: &mut SplitMix64,
) -> Vec<SourceFile> {
    let mut out = files.to_vec();
    let n = out.len();
    if n <= 1 {
        return out;
    }

    match perm_idx {
        0 => {}
        1 => {
            out.reverse();
        }
        2 => {
            out.rotate_left(1 % n);
        }
        3 => {
            out.rotate_right(1 % n);
            if n >= 4 {
                out.swap(1, 2);
            }
        }
        _ => {
            // Deterministic Fisher-Yates shuffle driven by SplitMix64.
            for i in (1..n).rev() {
                let j = rng.next_usize(i + 1);
                out.swap(i, j);
            }
        }
    }

    out
}

/// Deterministically generates a self-contained 5-module Diamond DAG workspace
/// (`src/base.gift` -> `{src/left.gift, src/right.gift}` -> `src/agg.gift` -> `src/app.gift`)
/// containing pure functions AND a Wall 2 `design` state machine so that
/// `compile_workspace_spine`, direct multi-file `emit_spine_multitarget_workspace`,
/// and `build_and_package_wire_bundle` all execute directly on the workspace.
pub fn generate_self_contained_diamond_design_workspace(seed: u64) -> Vec<SourceFile> {
    let mut rng = SplitMix64::new(seed);
    let base_offset = rng.range_i128(1, 50);
    let left_mult = rng.range_i128(2, 9);
    let left_bias = rng.range_i128(1, 40);
    let right_mult = rng.range_i128(2, 9);
    let right_bias = rng.range_i128(1, 40);
    let init_bal = rng.range_i128(100, 999);
    let p0 = rng.range_i128(10, 80);
    let p1 = rng.range_i128(10, 80);
    let scale = rng.range_i128(2, 7);

    let base_src = format!(
        "module repro.base;\n\n\
         pub fn base_unit(x: Int) -> Int {{\n\
         \x20   x +? {base_offset}\n\
         }}\n"
    );

    let left_src = format!(
        "module repro.left;\n\n\
         use repro.base;\n\n\
         pub fn left_quote(amount: Int, fee: Int) -> Int {{\n\
         \x20   (amount *? {left_mult}) +? (fee +? {left_bias})\n\
         }}\n"
    );

    let right_src = format!(
        "module repro.right;\n\n\
         use repro.base;\n\n\
         pub fn right_risk(amount: Int, fee: Int) -> Int {{\n\
         \x20   ((amount +? fee) *? {right_mult}) +? {right_bias}\n\
         }}\n"
    );

    let agg_src = format!(
        "module repro.agg;\n\n\
         use repro.left;\n\
         use repro.right;\n\n\
         pub fn agg_margin(a: Int, b: Int) -> Int {{\n\
         \x20   a +? b\n\
         }}\n\n\
         design Vault {{\n\
         \x20   state from_bal: Int = {init_bal};\n\
         \x20   state to_bal: Int = 0;\n\
         \x20   on Transfer(amt: Int) when from_bal >= amt {{\n\
         \x20       from_bal = from_bal -? amt;\n\
         \x20       to_bal = to_bal +? amt;\n\
         \x20   }}\n\
         \x20   spec conserves from_bal + to_bal;\n\
         }}\n"
    );

    let app_src = format!(
        "module repro.app;\n\n\
         use repro.agg;\n\n\
         pub fn main() -> Int {{\n\
         \x20   ({p0} +? {p1}) *? {scale}\n\
         }}\n"
    );

    vec![
        SourceFile {
            path: "src/app.gift".to_string(),
            content: app_src,
        },
        SourceFile {
            path: "src/agg.gift".to_string(),
            content: agg_src,
        },
        SourceFile {
            path: "src/right.gift".to_string(),
            content: right_src,
        },
        SourceFile {
            path: "src/left.gift".to_string(),
            content: left_src,
        },
        SourceFile {
            path: "src/base.gift".to_string(),
            content: base_src,
        },
    ]
}

/// Verifies bit-for-bit SHA-256 reproducibility for a single multi-file `.gift`
/// workspace across `permutations` file-order permutations.
///
/// Returns a [`ReproDeterminismReport`] scoped to this single workspace.
pub fn verify_single_workspace_reproducibility(
    crate_name: &str,
    files: &[SourceFile],
    seed: u64,
    permutations: usize,
) -> ReproDeterminismReport {
    let effective_perms = permutations.max(1);
    let mut rng = SplitMix64::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut total_artifact_hashes_compared = 0usize;
    let mut sha256_drift_incidents = 0usize;
    let mut failures = Vec::new();

    let baseline_files = permute_source_files(files, 0, &mut rng);
    let baseline = match compile_and_hash_workspace_permutation(crate_name, &baseline_files) {
        Ok(manifest) => manifest,
        Err(err) => {
            failures.push(format!(
                "workspace `{crate_name}` (seed=0x{seed:016x}) baseline perm #0 failed: {err}"
            ));
            return ReproDeterminismReport {
                workspaces_tested: 1,
                permutations_per_workspace: effective_perms,
                total_artifact_hashes_compared: 0,
                sha256_drift_incidents: 0,
                canonical_digest_hex: sha256_hex(b""),
                bit_exact_reproducible: false,
                failures,
            };
        }
    };

    for perm_idx in 1..effective_perms {
        let perm_files = permute_source_files(files, perm_idx, &mut rng);
        match compile_and_hash_workspace_permutation(crate_name, &perm_files) {
            Ok(candidate) => {
                for ((label, base_hash), (_, cand_hash)) in baseline
                    .labeled_digests()
                    .iter()
                    .zip(candidate.labeled_digests().iter())
                {
                    total_artifact_hashes_compared += 1;
                    if base_hash != cand_hash {
                        sha256_drift_incidents += 1;
                        failures.push(format!(
                            "SHA-256 drift in `{crate_name}` (seed=0x{seed:016x}) perm #{perm_idx} artifact `{label}`: baseline={base_hash}, got={cand_hash}"
                        ));
                    }
                }
            }
            Err(err) => {
                sha256_drift_incidents += 1;
                failures.push(format!(
                    "workspace `{crate_name}` (seed=0x{seed:016x}) perm #{perm_idx} failed: {err}"
                ));
            }
        }
    }

    let bit_exact_reproducible = sha256_drift_incidents == 0 && failures.is_empty();
    ReproDeterminismReport {
        workspaces_tested: 1,
        permutations_per_workspace: effective_perms,
        total_artifact_hashes_compared,
        sha256_drift_incidents,
        canonical_digest_hex: baseline.combined_sha256,
        bit_exact_reproducible,
        failures,
    }
}

/// Mechanically verifies the **Bit-for-Bit Reproducible Builds (SHA-256 Determinism
/// Theorem)** across `workspace_count` deterministically generated multi-file `.gift`
/// Diamond DAG workspaces × `permutations` input file-order permutations each.
///
/// Alternates between:
///
///   5-module cross-module Diamond DAGs (`generate_diamond_workspace_case`:
///   `types.gift` -> `{left_pricing.gift, right_risk.gift}` -> `aggregator.gift` -> `app.gift`), and
///
///   5-module self-contained Diamond DAGs with Wall 2 `design` state machines
///   (`generate_self_contained_diamond_design_workspace`:
///   `base.gift` -> `{left.gift, right.gift}` -> `agg.gift` -> `app.gift`).
pub fn verify_workspace_permutation_reproducibility(
    base_seed: u64,
    workspace_count: usize,
    permutations: usize,
) -> ReproDeterminismReport {
    let effective_perms = permutations.max(1);
    let mut master_rng = SplitMix64::new(base_seed);

    let mut workspaces_tested = 0usize;
    let mut total_artifact_hashes_compared = 0usize;
    let mut sha256_drift_incidents = 0usize;
    let mut failures = Vec::new();
    let mut corpus_digest_preimage = String::new();

    for ws_idx in 0..workspace_count {
        let ws_seed = master_rng.next_u64();
        let crate_name = format!("repro_ws_{ws_idx}");

        let files: Vec<SourceFile> = if ws_idx % 2 == 0 {
            generate_diamond_workspace_case(ws_seed).files
        } else {
            generate_self_contained_diamond_design_workspace(ws_seed)
        };

        let single =
            verify_single_workspace_reproducibility(&crate_name, &files, ws_seed, effective_perms);

        workspaces_tested += single.workspaces_tested;
        total_artifact_hashes_compared += single.total_artifact_hashes_compared;
        sha256_drift_incidents += single.sha256_drift_incidents;
        failures.extend(single.failures);
        let _ = writeln!(
            corpus_digest_preimage,
            "ws_{ws_idx}={}",
            single.canonical_digest_hex
        );
    }

    let canonical_digest_hex = sha256_hex(corpus_digest_preimage.as_bytes());
    let bit_exact_reproducible =
        sha256_drift_incidents == 0 && failures.is_empty() && workspaces_tested == workspace_count;

    ReproDeterminismReport {
        workspaces_tested,
        permutations_per_workspace: effective_perms,
        total_artifact_hashes_compared,
        sha256_drift_incidents,
        canonical_digest_hex,
        bit_exact_reproducible,
        failures,
    }
}

// ============================================================================
// Binary Wire Contract Tamper-Detection & Corruption Fuzzing
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WireContractKind {
    GftSpan1,
    Gfi1,
    Gfc1,
}

impl WireContractKind {
    const fn magic_len(self) -> usize {
        match self {
            Self::GftSpan1 => 8,
            Self::Gfi1 | Self::Gfc1 => 4,
        }
    }

    const fn len_field_offset(self) -> usize {
        self.magic_len() + 2
    }

    const fn label(self) -> &'static str {
        match self {
            Self::GftSpan1 => WIRE_MAGIC_GFTSPAN1,
            Self::Gfi1 => WIRE_MAGIC_GFI1,
            Self::Gfc1 => WIRE_MAGIC_GFC1,
        }
    }
}

/// Canonical Gift v1.0 programs exercising `/?`, `%?`, `&&`, `||`, `!`,
/// `spec forbid`, and `when a && b` guards to synthesize real `GFTSPAN1`,
/// `GFI1`, and `GFC1` binary wire bundles for tamper-detection fuzzing.
fn canonical_tamper_fuzz_programs() -> [(&'static str, &'static str, &'static str); 5] {
    [
        (
            "tamper_divmod_logic",
            "divmod_logic.gift",
            r#"
module tamper.divmod_logic;

pub fn split_fee(total: Int, parts: Int) -> Int {
    if parts > 0 && !(total < 0) {
        (total /? parts) +? (total %? parts)
    } else {
        0
    }
}

pub fn window_ok(a: Int, b: Int) -> Bool {
    (a > 0 && b > 0) || !(a == b)
}

pub fn main() -> Int {
    split_fee(125, 7)
}
"#,
        ),
        (
            "tamper_escrow_forbid",
            "escrow_forbid.gift",
            r#"
module tamper.escrow_forbid;

pub fn fee_share(amt: Int) -> Int {
    (amt /? 10) +? (amt %? 10)
}

design EscrowVault {
    state buyer: Int = 500;
    state seller: Int = 0;
    on Settle(amt: Int) when amt > 0 && amt <= buyer {
        buyer = buyer -? amt;
        seller = seller +? amt;
    }
    spec conserves buyer + seller;
    spec forbid buyer < 0 || seller < 0;
}
"#,
        ),
        (
            "tamper_demorgan_guard",
            "demorgan_guard.gift",
            r#"
module tamper.demorgan_guard;

pub fn clamp_ratio(num: Int, den: Int) -> Int {
    if !(den <= 0) && (num >= 0 || den > 1) {
        (num /? den) +? (num %? den)
    } else {
        0
    }
}

design Treasury {
    state reserve: Int = 1000;
    state payout: Int = 250;
    on Release(amt: Int) when !(amt <= 0 || amt > reserve) {
        reserve = reserve -? amt;
        payout = payout +? amt;
    }
    spec conserves reserve + payout;
    spec forbid reserve < 0;
    spec forbid payout < 0;
}
"#,
        ),
        (
            "tamper_clearing_house",
            "clearing_house.gift",
            r#"
module tamper.clearing_house;

pub fn batch_bucket(x: Int, y: Int) -> Int {
    let q: Int = (x +? y) /? 4;
    let r: Int = (x +? y) %? 4;
    if !(q < 0) && (r >= 0 || x == y) {
        q +? r
    } else {
        0
    }
}

design ClearingHouse {
    state hot_bal: Int = 800;
    state cold_bal: Int = 200;
    on Sweep(amt: Int) when amt > 0 && hot_bal >= amt {
        hot_bal = hot_bal -? amt;
        cold_bal = cold_bal +? amt;
    }
    on Refill(amt: Int) when amt > 0 && cold_bal >= amt {
        cold_bal = cold_bal -? amt;
        hot_bal = hot_bal +? amt;
    }
    spec conserves hot_bal + cold_bal;
    spec forbid hot_bal < 0 || cold_bal < 0;
}
"#,
        ),
        (
            "tamper_boolean_audit",
            "boolean_audit.gift",
            r#"
module tamper.boolean_audit;

pub fn audit_checksum(a: Int, b: Int, d: Int) -> Int {
    if d > 0 && !(a < 0 || b < 0) {
        ((a +? b) /? d) *? 3 +? ((a +? b) %? d)
    } else {
        1
    }
}

pub fn allow_route(active: Bool, blocked: Bool) -> Bool {
    (active && !blocked) || (!active && !blocked)
}

pub fn main() -> Int {
    audit_checksum(42, 19, 5)
}
"#,
        ),
    ]
}

/// Deterministically injects a guaranteed byte-level corruption into a valid
/// `GFTSPAN1`, `GFI1`, or `GFC1` wire payload across five fault classes:
///
///   `0`: magic header bit-flip (`0..magic_len`)
///
///   `1`: payload truncation (including empty, partial header, and `-1`/`-8` cutoffs)
///
///   `2`: `u32` LE length/count field corruption (`u32::MAX`, `+1`, `-1`, or bit-flip)
///
///   `3`: hash/digest byte flip (trailing 8-byte FNV-1a64 checksum or `GFI1` 4-hash tuple)
///
///   `4`: version bit-flip, interior payload bit-flip, or trailing-byte injection
fn inject_wire_corruption(
    original: &[u8],
    contract: WireContractKind,
    strategy: usize,
    rng: &mut SplitMix64,
) -> Vec<u8> {
    let mut mutated = original.to_vec();
    let len = mutated.len();
    if len == 0 {
        mutated.push(0xFF);
        return mutated;
    }

    let magic_len = contract.magic_len();
    let len_off = contract.len_field_offset();
    let bit_mask = 1u8 << rng.next_usize(8);

    match strategy % 5 {
        // 0. Magic header bit-flip.
        0 => {
            let idx = rng.next_usize(magic_len.min(len));
            mutated[idx] ^= bit_mask;
        }
        // 1. Payload truncation.
        1 => {
            let new_len = match rng.next_usize(6) {
                0 => 0,
                1 => magic_len.saturating_sub(1).min(len - 1),
                2 => (len_off + 2).min(len - 1),
                3 => len - 1,
                4 => len.saturating_sub(8).min(len - 1),
                _ => rng.next_usize(len),
            };
            mutated.truncate(new_len);
        }
        // 2. Length/count field corruption (`u32` LE at `len_off..len_off + 4`).
        2 => {
            if len >= len_off + 4 {
                let mut raw = [0u8; 4];
                raw.copy_from_slice(&mutated[len_off..len_off + 4]);
                let orig_val = u32::from_le_bytes(raw);
                let tampered = match rng.next_usize(4) {
                    0 => orig_val ^ (1u32 << rng.next_usize(32)),
                    1 => {
                        if orig_val == u32::MAX {
                            0
                        } else {
                            u32::MAX
                        }
                    }
                    2 => orig_val.wrapping_add(1),
                    _ => orig_val.wrapping_sub(1),
                };
                mutated[len_off..len_off + 4].copy_from_slice(&tampered.to_le_bytes());
            } else {
                mutated[0] ^= bit_mask;
            }
        }
        // 3. Hash/digest byte flip (trailing FNV-1a64 checksum or GFI1 4-hash tuple).
        3 => {
            let use_gfi1_tuple =
                matches!(contract, WireContractKind::Gfi1) && len >= 40 && rng.next_usize(2) == 0;
            if use_gfi1_tuple {
                let tuple_start = len - 40;
                let idx = tuple_start + rng.next_usize(32);
                mutated[idx] ^= bit_mask;
            } else {
                let digest_start = len.saturating_sub(8);
                let digest_span = len - digest_start;
                let idx = digest_start + rng.next_usize(digest_span);
                mutated[idx] ^= bit_mask;
            }
        }
        // 4. Version field bit-flip, interior payload bit-flip, or trailing bytes.
        _ => match rng.next_usize(3) {
            0 if len >= magic_len + 2 => {
                let idx = magic_len + rng.next_usize(2);
                mutated[idx] ^= bit_mask;
            }
            1 if len > len_off + 12 => {
                let body_start = len_off + 4;
                let body_end = len - 8;
                let idx = body_start + rng.next_usize(body_end - body_start);
                mutated[idx] ^= bit_mask;
            }
            _ => {
                let extra = 1 + rng.next_usize(4);
                for _ in 0..extra {
                    mutated.push((rng.next_u64() & 0xFF) as u8);
                }
            }
        },
    }

    if mutated == original {
        mutated[0] ^= 0x01;
    }

    mutated
}

/// Runs the **Binary Wire Contract Tamper-Detection & Corruption Fuzzer** across
/// real `SpineWireBundle`s (`GFTSPAN1`, `GFI1`, `GFC1`) compiled from canonical
/// Gift v1.0 programs (including `/?`, `%?`, `&&`, `||`, `!`, `spec forbid`, and
/// `when a && b` guards).
///
/// For each bundle, deterministically injects `mutations_per_bundle` byte-level
/// corruptions (magic header bit-flips, payload truncations, length/count field
/// corruptions, hash/digest byte flips, and version/payload/framing corruptions)
/// evenly across `gftspan1_bytes`, `gfi1_bytes`, and `gfc1_bytes`, verifying
/// that both the direct wire decoder (`decode_gftspan1` / `decode_gfi1` /
/// `decode_gfc1_envelope`) and `bundle.verify_roundtrip()` reject 100% of
/// tampered payloads with zero panics.
pub fn run_wire_bundle_tamper_detection_fuzzer(
    seed: u64,
    mutations_per_bundle: usize,
) -> Result<WireTamperFuzzReport, String> {
    let programs = canonical_tamper_fuzz_programs();
    let mut rng = SplitMix64::new(seed ^ 0x5749_5245_5441_4D50);

    let mut bundles_tested = 0usize;
    let mut corruptions_injected = 0usize;
    let mut corruptions_detected = 0usize;
    let mut false_accepts = 0usize;

    for (crate_name, file_name, source) in programs {
        let bundle = build_and_package_wire_bundle(crate_name, file_name, source).map_err(|diags| {
            let joined: Vec<String> = diags
                .iter()
                .map(|d| format!("[{}] {}", d.code, d.message))
                .collect();
            format!(
                "canonical tamper fuzz program `{crate_name}` ({file_name}) failed to compile: {}",
                joined.join("; ")
            )
        })?;

        if !bundle.roundtrip_verified || !bundle.verify_roundtrip() {
            return Err(format!(
                "clean wire bundle `{crate_name}` failed baseline round-trip verification"
            ));
        }

        decode_gftspan1(&bundle.gftspan1_bytes).map_err(|err| {
            format!("clean GFTSPAN1 payload for `{crate_name}` failed decode: {err}")
        })?;
        decode_gfi1(&bundle.gfi1_bytes)
            .map_err(|err| format!("clean GFI1 payload for `{crate_name}` failed decode: {err}"))?;
        decode_gfc1_envelope(&bundle.gfc1_bytes)
            .map_err(|err| format!("clean GFC1 payload for `{crate_name}` failed decode: {err}"))?;

        bundles_tested += 1;

        for mut_idx in 0..mutations_per_bundle {
            let contract = match mut_idx % 3 {
                0 => WireContractKind::GftSpan1,
                1 => WireContractKind::Gfi1,
                _ => WireContractKind::Gfc1,
            };
            let strategy = (mut_idx / 3) % 5;

            let mut mutated_bundle = bundle.clone();
            match contract {
                WireContractKind::GftSpan1 => {
                    mutated_bundle.gftspan1_bytes = inject_wire_corruption(
                        &bundle.gftspan1_bytes,
                        contract,
                        strategy,
                        &mut rng,
                    );
                }
                WireContractKind::Gfi1 => {
                    mutated_bundle.gfi1_bytes =
                        inject_wire_corruption(&bundle.gfi1_bytes, contract, strategy, &mut rng);
                }
                WireContractKind::Gfc1 => {
                    mutated_bundle.gfc1_bytes =
                        inject_wire_corruption(&bundle.gfc1_bytes, contract, strategy, &mut rng);
                }
            }

            let verification = catch_unwind(AssertUnwindSafe(|| {
                let direct_rejected = match contract {
                    WireContractKind::GftSpan1 => {
                        decode_gftspan1(&mutated_bundle.gftspan1_bytes).is_err()
                    }
                    WireContractKind::Gfi1 => decode_gfi1(&mutated_bundle.gfi1_bytes).is_err(),
                    WireContractKind::Gfc1 => {
                        decode_gfc1_envelope(&mutated_bundle.gfc1_bytes).is_err()
                    }
                };
                let roundtrip_rejected = !mutated_bundle.verify_roundtrip();
                direct_rejected && roundtrip_rejected
            }));

            corruptions_injected += 1;
            match verification {
                Ok(true) => {
                    corruptions_detected += 1;
                }
                Ok(false) => {
                    false_accepts += 1;
                }
                Err(_) => {
                    return Err(format!(
                        "decoder panicked on tampered {} payload for `{crate_name}` (mutation #{mut_idx}, strategy #{strategy})",
                        contract.label()
                    ));
                }
            }
        }
    }

    Ok(WireTamperFuzzReport {
        bundles_tested,
        corruptions_injected,
        corruptions_detected,
        false_accepts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_nist_test_vectors() {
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
    fn diamond_dag_independent_siblings_are_bit_exact_across_permutations() {
        // Explicit 5-module Diamond DAG where `left_pricing.gift` and `right_risk.gift`
        // are independent siblings in the dependency graph.
        let diamond = generate_diamond_workspace_case(0xD1A0_0001_2026_0001);
        assert_eq!(diamond.files.len(), 5);

        let report = verify_single_workspace_reproducibility(
            "diamond_sibling_repro",
            &diamond.files,
            0xD1A0_0001_2026_0001,
            12,
        );

        assert!(
            report.bit_exact_reproducible,
            "5-module Diamond DAG must be bit-exact across all 12 permutations: {:?}",
            report.failures
        );
        assert_eq!(report.sha256_drift_incidents, 0);
        assert_eq!(
            report.total_artifact_hashes_compared,
            11 * ARTIFACTS_PER_PERMUTATION
        );
        assert_eq!(report.canonical_digest_hex.len(), 64);

        // Also verify the self-contained 5-module Diamond DAG with Wall 2 `design Vault`.
        let design_diamond =
            generate_self_contained_diamond_design_workspace(0xD1A0_0002_2026_0002);
        let design_report = verify_single_workspace_reproducibility(
            "diamond_design_repro",
            &design_diamond,
            0xD1A0_0002_2026_0002,
            10,
        );
        assert!(
            design_report.bit_exact_reproducible,
            "5-module Wall 2 design Diamond DAG must be bit-exact across 10 permutations: {:?}",
            design_report.failures
        );
        assert_eq!(design_report.sha256_drift_incidents, 0);
        assert_eq!(
            design_report.total_artifact_hashes_compared,
            9 * ARTIFACTS_PER_PERMUTATION
        );
    }

    #[test]
    fn thirty_workspaces_by_six_permutations_180_builds_zero_sha256_drift() {
        let report = verify_workspace_permutation_reproducibility(0x5245_5052_4F5F_3138, 30, 6);

        assert_eq!(report.workspaces_tested, 30);
        assert_eq!(report.permutations_per_workspace, 6);
        assert_eq!(
            report.total_artifact_hashes_compared,
            30 * 5 * ARTIFACTS_PER_PERMUTATION
        );
        assert_eq!(report.sha256_drift_incidents, 0);
        assert!(
            report.bit_exact_reproducible,
            "expected 180/180 bit-exact reproducible builds with 0 drift: {:?}",
            report.failures
        );
        assert!(report.failures.is_empty());
        assert_eq!(report.canonical_digest_hex.len(), 64);
    }

    #[test]
    fn repeated_compilations_produce_identical_canonical_sha256_digest() {
        let first = verify_workspace_permutation_reproducibility(0xCAFE_BABE_2026_0042, 4, 4);
        let second = verify_workspace_permutation_reproducibility(0xCAFE_BABE_2026_0042, 4, 4);

        assert!(first.bit_exact_reproducible);
        assert_eq!(first, second);
        assert_eq!(first.canonical_digest_hex, second.canonical_digest_hex);
    }

    #[test]
    fn mutated_workspace_produces_distinct_sha256_digest() {
        let ws_a = generate_self_contained_diamond_design_workspace(0x1111_2222_3333_4444);
        let ws_b = generate_self_contained_diamond_design_workspace(0x5555_6666_7777_8888);

        let manifest_a = compile_and_hash_workspace_permutation("drift_probe", &ws_a)
            .expect("workspace A must compile");
        let manifest_b = compile_and_hash_workspace_permutation("drift_probe", &ws_b)
            .expect("workspace B must compile");

        assert_ne!(
            manifest_a.combined_sha256, manifest_b.combined_sha256,
            "distinct workspaces must yield distinct SHA-256 digests"
        );
        assert_ne!(
            manifest_a.workspace_lib_rs_sha256,
            manifest_b.workspace_lib_rs_sha256
        );
    }

    #[test]
    fn wire_bundle_tamper_detection_fuzzer_rejects_180_corruptions_with_zero_false_accepts() {
        let report = run_wire_bundle_tamper_detection_fuzzer(0x5441_4D50_4552_0180, 36)
            .expect("wire bundle tamper-detection fuzzer must complete with zero panics");

        assert_eq!(report.bundles_tested, 5);
        assert_eq!(report.corruptions_injected, 180);
        assert_eq!(report.corruptions_detected, 180);
        assert_eq!(report.false_accepts, 0);
    }

    #[test]
    fn wire_bundle_tamper_detection_fuzzer_is_deterministic_for_same_seed() {
        let first = run_wire_bundle_tamper_detection_fuzzer(0xDEAD_BEEF_2026_0099, 15)
            .expect("first tamper fuzzer run must succeed");
        let second = run_wire_bundle_tamper_detection_fuzzer(0xDEAD_BEEF_2026_0099, 15)
            .expect("second tamper fuzzer run must succeed");

        assert_eq!(first, second);
        assert_eq!(first.bundles_tested, 5);
        assert_eq!(first.corruptions_injected, 75);
        assert_eq!(first.corruptions_detected, 75);
        assert_eq!(first.false_accepts, 0);
    }
}
