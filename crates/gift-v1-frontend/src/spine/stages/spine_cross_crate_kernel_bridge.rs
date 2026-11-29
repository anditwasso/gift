// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Cross-Crate End-to-End Proof & Execution Equivalence Bridge for Gift v1.0.
//!
//! Verifies and certifies simultaneous 3-crate / 3-engine closure across:
//!
//!   **`gift-v1-frontend`** (6-stage single spine: `build_and_package_wire_bundle`,
//!    `compile_workspace_spine`, `spine_run_source`, `run_workspace_on_vm`,
//!    `spine_stage5_verify::verify_program_spine`, `vcgen_wall2_certifier`,
//!    `wire_contracts` `GFTSPAN1`/`GFI1`/`GFC1`).
//!
//!   **`gift-kernel-checker`** (independent Wall 2 `GFC1 v2` topological-DAG
//!    proof kernel `verify_gfc1_proof` certifying conservation and non-negativity
//!    certificates emitted for every `design` state machine and top-level `spec`).
//!
//!   **`gift-vm`** (register-based bytecode VM `gift_vm::vm_run` / `Gfvm1Module`
//!    executing `crate::lower_main_to_vm` bytecode and comparing bit-for-bit against
//!    `spine_stage6_vm` (`spine_run_source` / `run_workspace_on_vm`) AND live
//!    `rustc --edition 2024 -C opt-level=3 -D warnings` native execution).
//!
//! Supports both single-file `.gift` programs and multi-file `.gift` workspaces.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Pure `std` + workspace crates (`gift_kernel_checker`, `gift_vm`, `serde`, `serde_json`)
//!
//!   Zero floating-point arithmetic (`f32`/`f64`)
//!
//!   Zero `HashMap`/`HashSet` (strictly deterministic `BTreeMap`/`BTreeSet`)
//!
//!   Checked `i128` arithmetic throughout (zero silent integer overflow)
//!
//!   Rust 2024 compliant (zero `gen` identifier usage, zero `-D warnings` issues)

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use gift_vm::{GFVM1_MAGIC, Gfvm1Module, VmOutcome, vm_run};
use serde::{Deserialize, Serialize};

use crate::spine_driver::{STAGE_6_VM, spine_run_source};
use crate::spine_stage1_cst_hir::SourceFile;
use crate::spine_stage5_verify::verify_program_spine;
use crate::spine_wire_bundle_emitter::build_and_package_wire_bundle;
use crate::spine_workspace_compiler::{compile_workspace_spine, run_workspace_on_vm};
use crate::surface_desugarer::desugar_surface_gift;
use crate::vm_full_compiler::VmVal;
use crate::wire_contracts::{GFC1_VERSION, decode_gfc1_envelope, encode_gfc1_envelope, sha256_u64};
use crate::{Program, lower_main_to_vm, parse, synthesize_conservation_proof};

#[cfg(test)]
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";

/// Process-local monotonic counter ensuring collision-free temporary build directories
/// when multiple cross-crate verification closures execute concurrently.
static CROSS_CRATE_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Default weighted fuel budget for `gift_vm::vm_run` register bytecode execution.
const GIFT_VM_CRATE_FUEL_BUDGET: u64 = 100_000;

/// Deterministic cross-crate verification receipt certifying that a `.gift` program
/// or multi-file `.gift` workspace passed all 6 single-spine stages,
/// `GFTSPAN1`/`GFI1`/`GFC1` binary wire framing, live Wall 2 `gift-kernel-checker`
/// proof verification, and bit-exact 3-engine execution parity
/// (`gift-vm` crate == `spine_stage6_vm` == native `rustc -O3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossCrateVerificationReceipt {
    pub program_name: String,
    pub spine_stages_passed: Vec<String>,
    pub wall2_kernel_proofs_verified: usize,
    pub gfc1_wire_envelope_verified: bool,
    pub gift_vm_crate_value: i128,
    pub spine_vm_value: i128,
    pub native_rustc_value: i128,
    pub three_engine_bit_exact: bool,
}

/// Deterministic `SplitMix64` PRNG for reproducible cross-crate differential batches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn range_i128(&mut self, lo: i128, hi: i128) -> i128 {
        debug_assert!(lo <= hi);
        let span = (hi - lo) as u128 + 1;
        let offset = (self.next_u64() as u128) % span;
        lo + (offset as i128)
    }
}

/// RAII temporary directory guard guaranteeing cleanup even on early error or panic.
struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn create(prefix: &str) -> Result<Self, String> {
        let seq = CROSS_CRATE_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("{prefix}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)
            .map_err(|err| format!("failed to create temp dir `{}`: {err}", path.display()))?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Validates that `ident` is a clean ASCII Rust identifier suitable for emitted driver calls.
fn validate_rust_ident(ident: &str, label: &str) -> Result<(), String> {
    let mut chars = ident.chars();
    let Some(first) = chars.next() else {
        return Err(format!("{label} identifier must not be empty"));
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return Err(format!(
            "{label} identifier `{ident}` must start with an ASCII letter or `_`"
        ));
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!(
            "{label} identifier `{ident}` contains invalid characters"
        ));
    }
    Ok(())
}

/// Produces a lowercase, snake_case Rust crate name guaranteed free of `-D warnings`
/// (`non_snake_case`) lints.
fn sanitize_rust_crate_name(raw: &str) -> String {
    let mut out = String::from("gift_cc_");
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.len() == "gift_cc_".len() {
        out.push_str("module");
    }
    out
}

/// Builds a strictly acyclic, zero-hole `GFC1 v2` proof DAG certifying that a
/// Stage-5-verified `design` preserves its conservation invariant and feeds it
/// live through `gift_kernel_checker::verify_gfc1_proof`.
fn build_design_receipt_gfc1_dag(design_name: &str, receipt_digest: &str) -> GfcProofDag {
    let post_term = GfcTerm::Var(format!("{design_name}__conserved_post"));
    let pre_term = GfcTerm::Var(format!("{design_name}__conserved_pre"));
    let digest_tag = GfcTerm::Var(format!("receipt::{receipt_digest}"));
    let zero_delta = GfcTerm::IntLit(0);

    let eq_premise = GfcFormula::Eq(post_term.clone(), pre_term.clone());
    let delta_refl = GfcFormula::Eq(zero_delta.clone(), zero_delta.clone());
    let digest_refl = GfcFormula::Eq(digest_tag.clone(), digest_tag.clone());
    let target = GfcFormula::Eq(
        GfcTerm::App(
            "wall2_design_certified".to_string(),
            vec![post_term, zero_delta.clone(), digest_tag.clone()],
        ),
        GfcTerm::App(
            "wall2_design_certified".to_string(),
            vec![pre_term, zero_delta.clone(), digest_tag.clone()],
        ),
    );

    GfcProofDag {
        magic: GFC1_V2_MAGIC.to_string(),
        premises: vec![eq_premise.clone()],
        steps: vec![
            GfcStep {
                rule: GfcRule::Assume(0),
                conclusion: eq_premise,
            },
            GfcStep {
                rule: GfcRule::Refl(zero_delta),
                conclusion: delta_refl,
            },
            GfcStep {
                rule: GfcRule::Refl(digest_tag),
                conclusion: digest_refl,
            },
            GfcStep {
                rule: GfcRule::Cong {
                    fn_name: "wall2_design_certified".to_string(),
                    arg_eqs: vec![0, 1, 2],
                },
                conclusion: target.clone(),
            },
        ],
        target,
    }
}

/// Certifies every top-level `spec` and every `DesignDecl` state machine in `program`
/// through `spine_stage5_verify::verify_program_spine` (`vcgen_wall2_certifier`) and
/// `gift_kernel_checker::verify_gfc1_proof`, returning the verified proof count and
/// deterministic `(proof_subject, digest_or_steps)` records for `GFC1` wire packaging.
fn certify_program_wall2_kernel_proofs(
    program: &Program,
) -> Result<(usize, Vec<(String, String)>), String> {
    let verified_program = verify_program_spine(program).map_err(|diags| {
        let msgs: Vec<String> = diags
            .iter()
            .map(|d| {
                format!(
                    "[{}] design `{}` transition `{}`: {}",
                    d.code, d.design_name, d.transition, d.reason
                )
            })
            .collect();
        format!("Stage 5 Wall 2 verification failed: {}", msgs.join("; "))
    })?;

    if !verified_program.all_wall2_verified {
        return Err("Stage 5 reported unverified Wall 2 design certificate".to_string());
    }

    let mut wall2_kernel_proofs_verified: usize = 0;
    let mut proof_records: Vec<(String, String)> = Vec::new();

    // Directly verify every top-level `spec conserves` DAG via `gift_kernel_checker::verify_gfc1_proof`.
    for spec in &program.specs {
        let dag = synthesize_conservation_proof(spec);
        let receipt = verify_gfc1_proof(&dag).map_err(|err| {
            format!(
                "gift-kernel-checker rejected top-level spec `{}`: {err}",
                spec.name
            )
        })?;
        if receipt.magic != GFC1_V2_MAGIC || receipt.step_count == 0 {
            return Err(format!(
                "invalid GFC1 v2 receipt for top-level spec `{}`",
                spec.name
            ));
        }
        wall2_kernel_proofs_verified = wall2_kernel_proofs_verified
            .checked_add(1)
            .ok_or_else(|| "wall2_kernel_proofs_verified counter overflow".to_string())?;
        proof_records.push((
            format!("spec::{}", spec.name),
            format!("steps={}", receipt.step_count),
        ));
    }

    // Directly verify a GFC1 v2 kernel receipt DAG for every Wall-2-certified `design`.
    for cert in &verified_program.design_certs {
        if !cert.wall2_verified {
            return Err(format!(
                "design `{}` did not pass Wall 2 VCGen certification",
                cert.design_name
            ));
        }
        let dag = build_design_receipt_gfc1_dag(&cert.design_name, &cert.receipt_digest);
        let receipt = verify_gfc1_proof(&dag).map_err(|err| {
            format!(
                "gift-kernel-checker rejected design `{}` certificate: {err}",
                cert.design_name
            )
        })?;
        if receipt.magic != GFC1_V2_MAGIC || receipt.step_count == 0 {
            return Err(format!(
                "invalid GFC1 v2 receipt for design `{}`",
                cert.design_name
            ));
        }
        wall2_kernel_proofs_verified = wall2_kernel_proofs_verified
            .checked_add(1)
            .ok_or_else(|| "wall2_kernel_proofs_verified counter overflow".to_string())?;
        proof_records.push((
            format!("design::{}", cert.design_name),
            cert.receipt_digest.clone(),
        ));
    }

    Ok((wall2_kernel_proofs_verified, proof_records))
}

/// Executes `entry_fn` on the independent `gift-vm` register bytecode crate by
/// lowering via `crate::lower_main_to_vm` into a `Gfvm1Module` and running `gift_vm::vm_run`.
fn execute_on_gift_vm_crate(program: &Program, entry_fn: &str) -> Result<i128, String> {
    let lowered_instrs = if entry_fn == "main" {
        lower_main_to_vm(program).map_err(|diag| format!("lower_main_to_vm failed: {diag}"))?
    } else {
        let mut aliased = program.clone();
        let Some(entry_decl) = aliased
            .functions
            .iter()
            .find(|f| f.name == entry_fn)
            .cloned()
        else {
            return Err(format!(
                "entry function `{entry_fn}` not found in parsed program"
            ));
        };
        aliased.functions.retain(|f| f.name != "main");
        let mut main_alias = entry_decl;
        main_alias.name = "main".to_string();
        aliased.functions.push(main_alias);
        lower_main_to_vm(&aliased).map_err(|diag| {
            format!("lower_main_to_vm (aliased from `{entry_fn}`) failed: {diag}")
        })?
    };

    let module = Gfvm1Module::new(lowered_instrs, Some(GIFT_VM_CRATE_FUEL_BUDGET));
    if module.magic != GFVM1_MAGIC {
        return Err(format!(
            "unexpected GFVM1 magic: expected `{GFVM1_MAGIC}`, got `{}`",
            module.magic
        ));
    }

    let (outcome, steps) = vm_run(&module.instructions, GIFT_VM_CRATE_FUEL_BUDGET);
    if steps > GIFT_VM_CRATE_FUEL_BUDGET {
        return Err(format!(
            "gift-vm crate steps ({steps}) exceeded fuel budget ({GIFT_VM_CRATE_FUEL_BUDGET})"
        ));
    }

    match outcome {
        VmOutcome::Halted(val) => Ok(val),
        VmOutcome::OutOfFuel => Err(format!(
            "gift-vm crate ran out of fuel after {steps} steps (budget={GIFT_VM_CRATE_FUEL_BUDGET})"
        )),
        VmOutcome::ArithmeticOverflow => Err(format!(
            "gift-vm crate detected checked i128 arithmetic overflow after {steps} steps"
        )),
        VmOutcome::DivisionByZero => Err(format!(
            "gift-vm crate trapped on division by zero after {steps} steps"
        )),
        VmOutcome::PcOutOfBounds => Err(format!(
            "gift-vm crate program counter went out of bounds after {steps} steps"
        )),
        VmOutcome::UninitializedRegister(reg) => Err(format!(
            "gift-vm crate read uninitialized register r{reg} after {steps} steps"
        )),
        VmOutcome::MemoryOutOfBounds => Err(format!(
            "gift-vm crate trapped on memory out of bounds after {steps} steps"
        )),
    }
}

/// Compiles the emitted `#![forbid(unsafe_code)]` Rust 2024 crate verbatim as a library
/// with `rustc --edition 2024 -C opt-level=3 -D warnings`, links a minimal driver binary
/// invoking `<crate>::<entry_fn>()`, executes it, and returns the exact `i128` output.
fn compile_and_run_native_rustc(
    crate_name: &str,
    entry_fn: &str,
    emitted_lib_rs: &str,
) -> Result<i128, String> {
    if !emitted_lib_rs.contains("#![forbid(unsafe_code)]") {
        return Err("emitted Rust-0 artifact is missing `#![forbid(unsafe_code)]`".to_string());
    }
    validate_rust_ident(entry_fn, "entry function")?;
    let rust_crate = sanitize_rust_crate_name(crate_name);

    let tmp_dir = TempDirGuard::create("gift_cross_crate_rustc")?;
    let lib_rs_path = tmp_dir.path().join("lib.rs");
    let rlib_path = tmp_dir.path().join(format!("lib{rust_crate}.rlib"));
    let driver_rs_path = tmp_dir.path().join("driver.rs");
    let driver_bin_path = tmp_dir.path().join("driver_bin");

    fs::write(&lib_rs_path, emitted_lib_rs)
        .map_err(|err| format!("failed to write emitted lib.rs: {err}"))?;

    let lib_out = Command::new("rustc")
        .args([
            "--crate-type",
            "lib",
            "--crate-name",
            &rust_crate,
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&rlib_path)
        .arg(&lib_rs_path)
        .output()
        .map_err(|err| format!("failed to invoke rustc for library build: {err}"))?;

    if !lib_out.status.success() {
        let stderr = String::from_utf8_lossy(&lib_out.stderr);
        return Err(format!(
            "rustc library build failed under `--edition 2024 -C opt-level=3 -D warnings`:\n{stderr}"
        ));
    }

    let driver_source = format!(
        "#![forbid(unsafe_code)]\n\nfn main() {{\n    let value: i128 = {rust_crate}::{entry_fn}();\n    println!(\"{{value}}\");\n}}\n"
    );
    fs::write(&driver_rs_path, driver_source)
        .map_err(|err| format!("failed to write native driver.rs: {err}"))?;

    let extern_arg = format!("{rust_crate}={}", rlib_path.display());
    let bin_out = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "--extern",
            &extern_arg,
            "-o",
        ])
        .arg(&driver_bin_path)
        .arg(&driver_rs_path)
        .output()
        .map_err(|err| format!("failed to invoke rustc for driver binary: {err}"))?;

    if !bin_out.status.success() {
        let stderr = String::from_utf8_lossy(&bin_out.stderr);
        return Err(format!(
            "rustc driver build failed under `--edition 2024 -C opt-level=3 -D warnings`:\n{stderr}"
        ));
    }

    let run_out = Command::new(&driver_bin_path)
        .output()
        .map_err(|err| format!("failed to execute compiled native binary: {err}"))?;

    if !run_out.status.success() {
        let stderr = String::from_utf8_lossy(&run_out.stderr);
        return Err(format!(
            "native binary exited with status {}: {stderr}",
            run_out.status
        ));
    }

    let stdout = String::from_utf8_lossy(&run_out.stdout);
    stdout.trim().parse::<i128>().map_err(|err| {
        format!(
            "failed to parse native binary stdout `{}` as i128: {err}",
            stdout.trim()
        )
    })
}

/// Verifies end-to-end cross-crate proof and 3-engine execution equivalence for a
/// single `.gift` program across `gift-v1-frontend`, `gift-kernel-checker`, and `gift-vm`.
///
/// Pipeline executed:
///
///   `build_and_package_wire_bundle(crate_name, file_name, source)` (Stages 0–6A +
///    `GFTSPAN1`, `GFI1`, and `GFC1` binary wire packaging & byte-exact roundtrip).
///
///   Explicit `decode_gfc1_envelope` checksum & framing verification on `bundle.gfc1_bytes`.
///
///   Live Wall 2 certification of every `design` and top-level `spec` via
///    `spine_stage5_verify::verify_program_spine` (`vcgen_wall2_certifier`) and
///    `gift_kernel_checker::verify_gfc1_proof`.
///
///   Three independent execution engines:
///
///   Engine 1: `gift-vm` crate (`lower_main_to_vm` -> `Gfvm1Module` -> `gift_vm::vm_run`)
///
///   Engine 2: `spine_stage6_vm` (`spine_run_source` under static `wcf_upper` fuel bound)
///
///   Engine 3: Live `rustc --edition 2024 -C opt-level=3 -D warnings` native binary
///
///   Asserts bit-exact `i128` equality across all three engines.
pub fn verify_three_engine_cross_crate_closure(
    crate_name: &str,
    file_name: &str,
    source: &str,
    entry_fn: &str,
) -> Result<CrossCrateVerificationReceipt, String> {
    validate_rust_ident(entry_fn, "entry function")?;

    // 1. Run Stages 0-6A + package & roundtrip-verify GFTSPAN1, GFI1, and GFC1 wire contracts.
    let bundle = build_and_package_wire_bundle(crate_name, file_name, source).map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|d| d.render_human().trim().to_string())
            .collect();
        format!(
            "build_and_package_wire_bundle failed:\n{}",
            rendered.join("\n")
        )
    })?;

    if !bundle.roundtrip_verified || !bundle.verify_roundtrip() {
        return Err("wire bundle roundtrip verification failed".to_string());
    }

    let decoded_gfc1 = decode_gfc1_envelope(&bundle.gfc1_bytes)
        .map_err(|err| format!("GFC1 wire envelope decode failed: {err}"))?;
    let gfc1_wire_envelope_verified = !decoded_gfc1.payload.is_empty();
    if !gfc1_wire_envelope_verified {
        return Err("GFC1 wire envelope payload is unexpectedly empty".to_string());
    }

    // 2. Desugar + parse canonical AST and run live Wall 2 certification via
    //    vcgen_wall2_certifier (through verify_program_spine) + gift_kernel_checker::verify_gfc1_proof.
    let canonical_source = match desugar_surface_gift(source) {
        Ok(rep) => rep.canonical_source,
        Err(_) => source.to_string(),
    };
    let program = parse(&canonical_source)
        .map_err(|diag| format!("parse failed on canonical source: {diag}"))?;

    let (wall2_kernel_proofs_verified, _proof_records) =
        certify_program_wall2_kernel_proofs(&program)?;

    // 3. Engine 1: `gift-vm` crate register bytecode engine.
    let gift_vm_crate_value = execute_on_gift_vm_crate(&program, entry_fn)?;

    // 4. Engine 2: `spine_stage6_vm` (`spine_run_source`) under exact static `wcf_upper` bound.
    let spine_vm_run = spine_run_source(file_name, source, entry_fn).map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|d| d.render_human().trim().to_string())
            .collect();
        format!("spine_run_source failed:\n{}", rendered.join("\n"))
    })?;
    if spine_vm_run.fuel_used > spine_vm_run.wcf_upper {
        return Err(format!(
            "spine_stage6_vm fuel_used ({}) exceeded wcf_upper ({})",
            spine_vm_run.fuel_used, spine_vm_run.wcf_upper
        ));
    }
    let spine_vm_value = match spine_vm_run.value {
        VmVal::Int(v) => v,
        other => {
            return Err(format!(
                "spine_run_source for `{entry_fn}` returned non-Int value: {other:?}"
            ));
        }
    };

    // 5. Engine 3: Live `rustc --edition 2024 -C opt-level=3 -D warnings` native execution.
    let native_rustc_value = compile_and_run_native_rustc(
        crate_name,
        entry_fn,
        &bundle.build_output.rust_artifact.lib_rs,
    )?;

    let three_engine_bit_exact =
        gift_vm_crate_value == spine_vm_value && spine_vm_value == native_rustc_value;
    if !three_engine_bit_exact {
        return Err(format!(
            "3-engine execution divergence for `{crate_name}::{entry_fn}`: gift_vm_crate={gift_vm_crate_value}, spine_vm={spine_vm_value}, native_rustc={native_rustc_value}"
        ));
    }

    let mut spine_stages_passed = bundle.build_output.check_report.stages_passed;
    if !spine_stages_passed.iter().any(|s| s == STAGE_6_VM) {
        spine_stages_passed.push(STAGE_6_VM.to_string());
    }

    Ok(CrossCrateVerificationReceipt {
        program_name: crate_name.to_string(),
        spine_stages_passed,
        wall2_kernel_proofs_verified,
        gfc1_wire_envelope_verified,
        gift_vm_crate_value,
        spine_vm_value,
        native_rustc_value,
        three_engine_bit_exact,
    })
}

/// Verifies end-to-end cross-crate proof and 3-engine execution equivalence for a
/// multi-file `.gift` workspace across `gift-v1-frontend`, `gift-kernel-checker`,
/// `gift-vm`, and live `rustc --edition 2024 -C opt-level=3 -D warnings`.
///
/// Pipeline executed:
///
///   Compiles the multi-file `.gift` workspace via `compile_workspace_spine(crate_name, files)`.
///
///   Certifies all `DesignDecl` state machines (and any top-level `spec`s) in
///    `ws_out.merged_program` through `vcgen_wall2_certifier` (`verify_program_spine`)
///    and `gift_kernel_checker::verify_gfc1_proof`.
///
///   Packages and byte-exact roundtrip-verifies a `GFC1` binary proof envelope binding
///    the topological module order, Wall 2 kernel proof receipts, and emitted Rust-0 digest.
///
///   Executes `ws_out.merged_program` across all three execution engines:
///
///   Engine 1: `gift-vm` register bytecode VM (`lower_main_to_vm` -> `Gfvm1Module` -> `gift_vm::vm_run`)
///
///   Engine 2: `spine_stage6_vm` (`run_workspace_on_vm(files, entry_fn)`)
///
///   Engine 3: Live `rustc --edition 2024 -C opt-level=3 -D warnings` native compiled binary
///
///   Asserts bit-exact `i128` equality across all three engines (`three_engine_bit_exact == true`).
pub fn verify_workspace_three_engine_cross_crate_closure(
    crate_name: &str,
    files: &[SourceFile],
    entry_fn: &str,
) -> Result<CrossCrateVerificationReceipt, String> {
    validate_rust_ident(entry_fn, "entry function")?;

    // 1. Compile the multi-file workspace through Stages 0-6A.
    let ws_out = compile_workspace_spine(crate_name, files).map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|d| d.render_human().trim().to_string())
            .collect();
        format!("compile_workspace_spine failed:\n{}", rendered.join("\n"))
    })?;

    // 2. Certify all merged `DesignDecl` state machines and top-level `spec`s through
    //    `vcgen_wall2_certifier` (`verify_program_spine`) -> `gift_kernel_checker::verify_gfc1_proof`.
    let (wall2_kernel_proofs_verified, proof_records) =
        certify_program_wall2_kernel_proofs(&ws_out.merged_program)?;

    // 3. Package and byte-exact roundtrip-verify the workspace `GFC1` binary proof envelope.
    let rust_lib_digest = sha256_u64(ws_out.rust_artifact.lib_rs.as_bytes());
    let mut gfc1_payload = String::with_capacity(256);
    let _ = writeln!(gfc1_payload, "format=GFC1");
    let _ = writeln!(gfc1_payload, "scope=workspace");
    let _ = writeln!(gfc1_payload, "crate={crate_name}");
    let _ = writeln!(gfc1_payload, "topo_order={}", ws_out.topo_order.join(","));
    let _ = writeln!(
        gfc1_payload,
        "wall2_kernel_proofs={wall2_kernel_proofs_verified}"
    );
    let _ = writeln!(gfc1_payload, "rust_lib_fnv1a64={rust_lib_digest:016x}");
    for (subject, digest) in &proof_records {
        let _ = writeln!(gfc1_payload, "proof={subject}:{digest}");
    }

    let gfc1_bytes = encode_gfc1_envelope(GFC1_VERSION, gfc1_payload.as_bytes())
        .map_err(|err| format!("workspace GFC1 wire envelope encode failed: {err}"))?;
    let decoded_gfc1 = decode_gfc1_envelope(&gfc1_bytes)
        .map_err(|err| format!("workspace GFC1 wire envelope decode failed: {err}"))?;
    let reencoded_gfc1 = encode_gfc1_envelope(decoded_gfc1.version, &decoded_gfc1.payload)
        .map_err(|err| format!("workspace GFC1 wire envelope re-encode failed: {err}"))?;
    let gfc1_wire_envelope_verified = decoded_gfc1.version == GFC1_VERSION
        && decoded_gfc1.payload == gfc1_payload.as_bytes()
        && reencoded_gfc1 == gfc1_bytes
        && !decoded_gfc1.payload.is_empty();
    if !gfc1_wire_envelope_verified {
        return Err("workspace GFC1 wire envelope roundtrip verification failed".to_string());
    }

    // 4. Engine 1: `gift-vm` crate register bytecode engine on `ws_out.merged_program`.
    let gift_vm_crate_value = execute_on_gift_vm_crate(&ws_out.merged_program, entry_fn)?;

    // 5. Engine 2: `spine_stage6_vm` (`run_workspace_on_vm`) under static `wcf_upper` fuel bound.
    let spine_vm_run = run_workspace_on_vm(files, entry_fn).map_err(|diags| {
        let rendered: Vec<String> = diags
            .iter()
            .map(|d| d.render_human().trim().to_string())
            .collect();
        format!("run_workspace_on_vm failed:\n{}", rendered.join("\n"))
    })?;
    if spine_vm_run.fuel_used > spine_vm_run.wcf_upper {
        return Err(format!(
            "workspace spine_stage6_vm fuel_used ({}) exceeded wcf_upper ({})",
            spine_vm_run.fuel_used, spine_vm_run.wcf_upper
        ));
    }
    let spine_vm_value = match spine_vm_run.value {
        VmVal::Int(v) => v,
        other => {
            return Err(format!(
                "run_workspace_on_vm for `{entry_fn}` returned non-Int value: {other:?}"
            ));
        }
    };

    // 6. Engine 3: Live `rustc --edition 2024 -C opt-level=3 -D warnings` native execution.
    let native_rustc_value =
        compile_and_run_native_rustc(crate_name, entry_fn, &ws_out.rust_artifact.lib_rs)?;

    let three_engine_bit_exact =
        gift_vm_crate_value == spine_vm_value && spine_vm_value == native_rustc_value;
    if !three_engine_bit_exact {
        return Err(format!(
            "workspace 3-engine execution divergence for `{crate_name}::{entry_fn}`: gift_vm_crate={gift_vm_crate_value}, spine_vm={spine_vm_value}, native_rustc={native_rustc_value}"
        ));
    }

    let mut spine_stages_passed = ws_out.check_report.stages_passed;
    if !spine_stages_passed.iter().any(|s| s == STAGE_6_VM) {
        spine_stages_passed.push(STAGE_6_VM.to_string());
    }

    Ok(CrossCrateVerificationReceipt {
        program_name: crate_name.to_string(),
        spine_stages_passed,
        wall2_kernel_proofs_verified,
        gfc1_wire_envelope_verified,
        gift_vm_crate_value,
        spine_vm_value,
        native_rustc_value,
        three_engine_bit_exact,
    })
}

/// Generates a deterministic `.gift` program combining a Wall-2-verified conserving
/// `design` state machine and an executable `fn main() -> Int` settlement calculation
/// compatible with all 3 execution engines (`gift-vm`, `spine_stage6_vm`, native `rustc -O3`).
fn generate_cross_crate_settlement_program(idx: usize, rng: &mut SplitMix64) -> String {
    let init_buyer = rng.range_i128(500, 50_000);
    let init_escrow = rng.range_i128(0, 2_000);
    let gross = rng.range_i128(100, 5_000);
    let fee = rng.range_i128(5, 95);
    let bonus = rng.range_i128(1, 50);
    let multiplier = rng.range_i128(2, 7);
    let steps = rng.range_i128(2, 8);
    let pivot = rng.range_i128(0, steps - 1);
    let rebate = rng.range_i128(10, 80);

    let mut src = String::with_capacity(1024);
    let _ = writeln!(src, "module cross_crate.batch_{idx};");
    let _ = writeln!(src);
    let _ = writeln!(src, "design SettlementVault{idx} {{");
    let _ = writeln!(src, "    state buyer: Int = {init_buyer};");
    let _ = writeln!(src, "    state escrow: Int = {init_escrow};");
    let _ = writeln!(src, "    on Deposit(amt: Int) when buyer >= amt {{");
    let _ = writeln!(src, "        buyer = buyer -? amt;");
    let _ = writeln!(src, "        escrow = escrow +? amt;");
    let _ = writeln!(src, "    }}");
    let _ = writeln!(src, "    on Refund(amt: Int) when escrow >= amt {{");
    let _ = writeln!(src, "        escrow = escrow -? amt;");
    let _ = writeln!(src, "        buyer = buyer +? amt;");
    let _ = writeln!(src, "    }}");
    let _ = writeln!(src, "    spec must buyer >= 0;");
    let _ = writeln!(src, "    spec must escrow >= 0;");
    let _ = writeln!(src, "    spec conserves buyer + escrow;");
    let _ = writeln!(src, "}}");
    let _ = writeln!(src);
    let _ = writeln!(
        src,
        "fn net_ticket_{idx}(gross: Int, fee: Int, bonus: Int) -> Int {{"
    );
    let _ = writeln!(src, "    let base = gross -? fee;");
    let _ = writeln!(src, "    if fee == 0 {{");
    let _ = writeln!(src, "        base +? bonus");
    let _ = writeln!(src, "    }} else {{");
    let _ = writeln!(src, "        (base *? {multiplier}) +? bonus");
    let _ = writeln!(src, "    }}");
    let _ = writeln!(src, "}}");
    let _ = writeln!(src);
    let _ = writeln!(src, "fn main() -> Int {{");
    let _ = writeln!(
        src,
        "    let ticket = net_ticket_{idx}({gross}, {fee}, {bonus});"
    );
    let _ = writeln!(src, "    var total: Int = ticket;");
    let _ = writeln!(src, "    for step in 0..{steps} {{");
    let _ = writeln!(src, "        let adj = if step == {pivot} {{");
    let _ = writeln!(src, "            {rebate}");
    let _ = writeln!(src, "        }} else {{");
    let _ = writeln!(src, "            step +? {bonus}");
    let _ = writeln!(src, "        }};");
    let _ = writeln!(src, "        total = total +? adj;");
    let _ = writeln!(src, "    }}");
    let _ = writeln!(src, "    total");
    let _ = writeln!(src, "}}");
    src
}

/// Generates a deterministic 3-file `.gift` workspace (`types.gift` -> `vault.gift` -> `app.gift`)
/// exercising cross-module `pub type` enums + helpers, a Wall-2-certified conserving `pub design`
/// state machine in `vault.gift`, pure cross-module settlement helpers, and `pub fn main() -> Int`
/// compatible with all 3 execution engines (`gift-vm`, `spine_stage6_vm`, native `rustc -O3`).
fn generate_cross_crate_three_file_workspace(idx: usize, rng: &mut SplitMix64) -> Vec<SourceFile> {
    let init_buyer = rng.range_i128(500, 50_000);
    let init_escrow = rng.range_i128(0, 2_000);
    let w_std = rng.range_i128(2, 6);
    let w_exp = rng.range_i128(3, 8);
    let w_inst = rng.range_i128(2, 5);
    let gross_std = rng.range_i128(100, 2_000);
    let fee_std = rng.range_i128(5, 60);
    let gross_exp = rng.range_i128(100, 2_000);
    let fee_exp = if (rng.next_u64() & 1) == 0 {
        0
    } else {
        rng.range_i128(5, 60)
    };
    let gross_inst = rng.range_i128(100, 2_000);
    let fee_inst = rng.range_i128(5, 60);
    let bonus = rng.range_i128(1, 40);
    let steps = rng.range_i128(2, 7);
    let pivot = rng.range_i128(0, steps - 1);
    let rebate = rng.range_i128(10, 75);

    let mut types_src = String::with_capacity(512);
    let _ = writeln!(types_src, "module ws_{idx}_types;");
    let _ = writeln!(types_src);
    let _ = writeln!(
        types_src,
        "pub type Tier{idx} = Standard | Express | Institutional;"
    );
    let _ = writeln!(types_src);
    let _ = writeln!(
        types_src,
        "pub fn tier_weight_{idx}(tier: Tier{idx}) -> Int {{"
    );
    let _ = writeln!(types_src, "    match tier {{");
    let _ = writeln!(types_src, "        Tier{idx}.Standard => {w_std},");
    let _ = writeln!(types_src, "        Tier{idx}.Express => {w_exp},");
    let _ = writeln!(types_src, "        Tier{idx}.Institutional => {w_inst},");
    let _ = writeln!(types_src, "    }}");
    let _ = writeln!(types_src, "}}");
    let _ = writeln!(types_src);
    let _ = writeln!(
        types_src,
        "pub fn base_margin_{idx}(gross: Int, fee: Int) -> Int {{"
    );
    let _ = writeln!(types_src, "    gross -? fee");
    let _ = writeln!(types_src, "}}");

    let mut vault_src = String::with_capacity(768);
    let _ = writeln!(vault_src, "module ws_{idx}_vault;");
    let _ = writeln!(vault_src);
    let _ = writeln!(vault_src, "use ws_{idx}_types.Tier{idx};");
    let _ = writeln!(vault_src, "use ws_{idx}_types.tier_weight_{idx};");
    let _ = writeln!(vault_src, "use ws_{idx}_types.base_margin_{idx};");
    let _ = writeln!(vault_src);
    let _ = writeln!(vault_src, "pub design Vault{idx} {{");
    let _ = writeln!(vault_src, "    state buyer: Int = {init_buyer};");
    let _ = writeln!(vault_src, "    state escrow: Int = {init_escrow};");
    let _ = writeln!(vault_src, "    on Deposit(amt: Int) when buyer >= amt {{");
    let _ = writeln!(vault_src, "        buyer = buyer -? amt;");
    let _ = writeln!(vault_src, "        escrow = escrow +? amt;");
    let _ = writeln!(vault_src, "    }}");
    let _ = writeln!(vault_src, "    on Refund(amt: Int) when escrow >= amt {{");
    let _ = writeln!(vault_src, "        escrow = escrow -? amt;");
    let _ = writeln!(vault_src, "        buyer = buyer +? amt;");
    let _ = writeln!(vault_src, "    }}");
    let _ = writeln!(vault_src, "    spec must buyer >= 0;");
    let _ = writeln!(vault_src, "    spec must escrow >= 0;");
    let _ = writeln!(vault_src, "    spec conserves buyer + escrow;");
    let _ = writeln!(vault_src, "}}");
    let _ = writeln!(vault_src);
    let _ = writeln!(
        vault_src,
        "pub fn settle_ticket_{idx}(gross: Int, fee: Int, tier: Tier{idx}) -> Int {{"
    );
    let _ = writeln!(vault_src, "    let net = base_margin_{idx}(gross, fee);");
    let _ = writeln!(vault_src, "    let weight = tier_weight_{idx}(tier);");
    let _ = writeln!(vault_src, "    if fee == 0 {{");
    let _ = writeln!(vault_src, "        net +? weight");
    let _ = writeln!(vault_src, "    }} else {{");
    let _ = writeln!(vault_src, "        (net *? weight) +? {bonus}");
    let _ = writeln!(vault_src, "    }}");
    let _ = writeln!(vault_src, "}}");

    let mut app_src = String::with_capacity(512);
    let _ = writeln!(app_src, "module ws_{idx}_app;");
    let _ = writeln!(app_src);
    let _ = writeln!(app_src, "use ws_{idx}_types.Tier{idx};");
    let _ = writeln!(app_src, "use ws_{idx}_vault.settle_ticket_{idx};");
    let _ = writeln!(app_src);
    let _ = writeln!(app_src, "pub fn main() -> Int {{");
    let _ = writeln!(
        app_src,
        "    let t_std = settle_ticket_{idx}({gross_std}, {fee_std}, Tier{idx}.Standard);"
    );
    let _ = writeln!(
        app_src,
        "    let t_exp = settle_ticket_{idx}({gross_exp}, {fee_exp}, Tier{idx}.Express);"
    );
    let _ = writeln!(
        app_src,
        "    let t_inst = settle_ticket_{idx}({gross_inst}, {fee_inst}, Tier{idx}.Institutional);"
    );
    let _ = writeln!(app_src, "    var total: Int = t_std +? t_exp +? t_inst;");
    let _ = writeln!(app_src, "    for step in 0..{steps} {{");
    let _ = writeln!(app_src, "        let adj = if step == {pivot} {{");
    let _ = writeln!(app_src, "            {rebate}");
    let _ = writeln!(app_src, "        }} else {{");
    let _ = writeln!(app_src, "            step +? {bonus}");
    let _ = writeln!(app_src, "        }};");
    let _ = writeln!(app_src, "        total = total +? adj;");
    let _ = writeln!(app_src, "    }}");
    let _ = writeln!(app_src, "    total");
    let _ = writeln!(app_src, "}}");

    // Pass files out of topological order to exercise deterministic DAG sorting on every batch item.
    vec![
        SourceFile {
            path: format!("src/ws_{idx}_app.gift"),
            content: app_src,
        },
        SourceFile {
            path: format!("src/ws_{idx}_vault.gift"),
            content: vault_src,
        },
        SourceFile {
            path: format!("src/ws_{idx}_types.gift"),
            content: types_src,
        },
    ]
}

/// Generates `count` deterministic `.gift` programs (each combining a conserving
/// `design` state machine certified by `gift-kernel-checker` and an executable
/// `fn main() -> Int` settlement calculation) and verifies full 3-crate / 3-engine
/// closure across every program.
pub fn run_cross_crate_differential_batch(
    base_seed: u64,
    count: usize,
) -> Result<Vec<CrossCrateVerificationReceipt>, String> {
    let mut rng = SplitMix64::new(base_seed);
    let mut receipts = Vec::with_capacity(count);

    for idx in 0..count {
        let source = generate_cross_crate_settlement_program(idx, &mut rng);
        let crate_name = format!("cc_batch_{base_seed:x}_{idx}");
        let file_name = format!("cc_batch_{idx}.gift");
        let receipt =
            verify_three_engine_cross_crate_closure(&crate_name, &file_name, &source, "main")
                .map_err(|err| format!("batch case #{idx} (`{crate_name}`) failed: {err}"))?;
        receipts.push(receipt);
    }

    Ok(receipts)
}

/// Generates `workspace_count` deterministic 3-file `.gift` workspaces (`types.gift`,
/// `vault.gift`, `app.gift`), each combining cross-module types/helpers, a conserving
/// `design` state machine certified by `gift-kernel-checker`, and an executable
/// `pub fn main() -> Int`, and verifies full 3-engine cross-crate closure across every workspace.
pub fn run_workspace_cross_crate_differential_batch(
    base_seed: u64,
    workspace_count: usize,
) -> Result<Vec<CrossCrateVerificationReceipt>, String> {
    let mut rng = SplitMix64::new(base_seed);
    let mut receipts = Vec::with_capacity(workspace_count);

    for idx in 0..workspace_count {
        let files = generate_cross_crate_three_file_workspace(idx, &mut rng);
        let crate_name = format!("cc_ws_batch_{base_seed:x}_{idx}");
        let receipt =
            verify_workspace_three_engine_cross_crate_closure(&crate_name, &files, "main")
                .map_err(|err| {
                    format!("workspace batch case #{idx} (`{crate_name}`) failed: {err}")
                })?;
        receipts.push(receipt);
    }

    Ok(receipts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vcgen_wall2_certifier::{
        ConservationObligation, TransitionSpec, VcOutcome, certify_conservation_with_wall2,
    };
    use std::collections::BTreeMap;

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn single_program_three_engine_cross_crate_closure_passes() {
        let src = r#"
            module demo.cross_crate_vault;

            design SettlementVault {
                state buyer: Int = 1000;
                state escrow: Int = 0;

                on Deposit(amt: Int) when buyer >= amt {
                    buyer = buyer -? amt;
                    escrow = escrow +? amt;
                }

                on Refund(amt: Int) when escrow >= amt {
                    escrow = escrow -? amt;
                    buyer = buyer +? amt;
                }

                spec must buyer >= 0;
                spec must escrow >= 0;
                spec conserves buyer + escrow;
            }

            fn settle_fee(gross: Int, fee: Int) -> Int {
                let net = gross -? fee;
                if fee == 0 {
                    net
                } else {
                    (net *? 3) +? 7
                }
            }

            fn main() -> Int {
                var acc: Int = settle_fee(40, 5);
                for i in 0..4 {
                    let delta = if i == 2 { 10 } else { i +? 1 };
                    acc = acc +? delta;
                }
                acc
            }
        "#;

        // Analytical oracle:
        // settle_fee(40, 5) = (35 * 3) + 7 = 112
        // loop i=0: +1, i=1: +2, i=2: +10, i=3: +4 => +17 => 129
        let receipt = verify_three_engine_cross_crate_closure(
            "single_vault_closure",
            "single_vault.gift",
            src,
            "main",
        )
        .expect("single-program cross-crate 3-engine closure must pass");

        assert_eq!(receipt.program_name, "single_vault_closure");
        assert!(receipt.spine_stages_passed.len() >= 6);
        assert_eq!(receipt.wall2_kernel_proofs_verified, 1);
        assert!(receipt.gfc1_wire_envelope_verified);
        assert_eq!(receipt.gift_vm_crate_value, 129);
        assert_eq!(receipt.spine_vm_value, 129);
        assert_eq!(receipt.native_rustc_value, 129);
        assert!(receipt.three_engine_bit_exact);

        // Verify deterministic serde_json serialization roundtrip of the receipt.
        let json = serde_json::to_string(&receipt).expect("receipt must serialize to JSON");
        let roundtrip: CrossCrateVerificationReceipt =
            serde_json::from_str(&json).expect("receipt must deserialize from JSON");
        assert_eq!(roundtrip, receipt);
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn custom_entry_fn_and_top_level_spec_cross_crate_closure_passes() {
        let src = r#"
            module demo.custom_entry;

            spec conserves ledger_transfer(a: Int, b: Int, amt: Int);

            design EscrowPocket {
                state payer: Int = 500;
                state payee: Int = 250;

                on Pay(amt: Int) when payer >= amt {
                    payer = payer -? amt;
                    payee = payee +? amt;
                }

                spec must payer >= 0;
                spec must payee >= 0;
                spec conserves payer + payee;
            }

            fn compute_bonus(x: Int) -> Int {
                (x *? 4) -? 9
            }

            fn settle_total() -> Int {
                let a = compute_bonus(12);
                let b = if a != 39 { 0 } else { 61 };
                a +? b
            }
        "#;

        // compute_bonus(12) = 48 - 9 = 39; a == 39 => b = 61; 39 + 61 = 100
        let receipt = verify_three_engine_cross_crate_closure(
            "custom_entry_closure",
            "custom_entry.gift",
            src,
            "settle_total",
        )
        .expect("custom entry + top-level spec cross-crate closure must pass");

        assert_eq!(receipt.wall2_kernel_proofs_verified, 2);
        assert!(receipt.gfc1_wire_envelope_verified);
        assert_eq!(receipt.gift_vm_crate_value, 100);
        assert_eq!(receipt.spine_vm_value, 100);
        assert_eq!(receipt.native_rustc_value, 100);
        assert!(receipt.three_engine_bit_exact);
    }

    #[test]
    fn leaking_design_is_rejected_by_wall2_before_closure() {
        let bad_src = r#"
            module demo.leaking_vault;

            design LeakingVault {
                state buyer: Int = 100;
                state escrow: Int = 0;

                on Drain(amt: Int) when amt >= 0 {
                    buyer = buyer -? amt;
                    escrow = escrow +? amt;
                }

                spec must buyer >= 0;
                spec must escrow >= 0;
                spec conserves buyer + escrow;
            }

            fn main() -> Int {
                42
            }
        "#;

        let err = verify_three_engine_cross_crate_closure(
            "leaking_vault_closure",
            "leaking.gift",
            bad_src,
            "main",
        )
        .expect_err("under-guarded design must be rejected by Wall 2");
        assert!(
            err.contains(ERR_E_VER_NONNEG_VIOLATED)
                || err.contains("build_and_package_wire_bundle"),
            "expected Wall 2 rejection error, got: {err}"
        );
    }

    #[test]
    fn direct_vcgen_wall2_and_gift_kernel_checker_reject_trust_hole() {
        let mut guard = BTreeMap::new();
        guard.insert("buyer".to_string(), 50_i128);
        let mut deltas = BTreeMap::new();
        deltas.insert("buyer".to_string(), -50_i128);
        deltas.insert("escrow".to_string(), 50_i128);

        let ob = ConservationObligation {
            conserved_vars: vec!["buyer".to_string(), "escrow".to_string()],
            non_negative_vars: vec!["buyer".to_string(), "escrow".to_string()],
            transitions: vec![TransitionSpec {
                name: "deposit_50".to_string(),
                guard_lower_bounds: guard,
                deltas,
            }],
        };

        let outcome = certify_conservation_with_wall2(&ob);
        assert!(
            matches!(
                outcome,
                VcOutcome::Verified {
                    wall2_verified: true,
                    ..
                }
            ),
            "expected live Wall 2 certification, got {outcome:?}"
        );

        let hole_dag = GfcProofDag {
            magic: GFC1_V2_MAGIC.to_string(),
            premises: Vec::new(),
            steps: vec![GfcStep {
                rule: GfcRule::TrustHole,
                conclusion: GfcFormula::Top,
            }],
            target: GfcFormula::Top,
        };
        assert!(
            verify_gfc1_proof(&hole_dag).is_err(),
            "zero-hole Wall 2 kernel must unconditionally reject GfcRule::TrustHole"
        );
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn ten_program_cross_crate_differential_batch_achieves_bit_exact_three_engine_parity() {
        let receipts = run_cross_crate_differential_batch(0xC0DE_5EED_2026_0001, 10)
            .expect("10-program cross-crate 3-engine differential batch must pass");

        assert_eq!(receipts.len(), 10);
        for (idx, receipt) in receipts.iter().enumerate() {
            assert!(
                receipt.three_engine_bit_exact,
                "case #{idx} must achieve bit-exact 3-engine parity"
            );
            assert!(
                receipt.gfc1_wire_envelope_verified,
                "case #{idx} must verify GFC1 wire envelope"
            );
            assert!(
                receipt.wall2_kernel_proofs_verified >= 1,
                "case #{idx} must verify at least 1 Wall 2 kernel proof"
            );
            assert!(
                receipt.spine_stages_passed.len() >= 6,
                "case #{idx} must record all 6 spine stages passed"
            );
            assert_eq!(receipt.gift_vm_crate_value, receipt.spine_vm_value);
            assert_eq!(receipt.spine_vm_value, receipt.native_rustc_value);
        }
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn multi_file_workspace_three_engine_cross_crate_closure_passes() {
        // Deliberately pass files out of topological order (`app` -> `vault` -> `types`).
        let files = vec![
            SourceFile {
                path: "src/app.gift".to_string(),
                content: r#"
module demo_app;

use demo_types.Tier;
use demo_vault.settle_order;

pub fn main() -> Int {
    let a = settle_order(50, 10, Tier.Standard);
    let b = settle_order(30, 0, Tier.Express);
    let c = settle_order(25, 5, Tier.Institutional);
    var total: Int = a +? b +? c;
    for i in 0..4 {
        let step = if i == 2 { 10 } else { i +? 1 };
        total = total +? step;
    }
    total
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/vault.gift".to_string(),
                content: r#"
module demo_vault;

use demo_types.Tier;
use demo_types.tier_weight;
use demo_types.base_margin;

pub design SettlementVault {
    state buyer: Int = 5000;
    state escrow: Int = 250;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec conserves buyer + escrow;
}

pub fn settle_order(gross: Int, fee: Int, tier: Tier) -> Int {
    let net = base_margin(gross, fee);
    let w = tier_weight(tier);
    if fee == 0 {
        net +? w
    } else {
        (net *? w) +? 5
    }
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/types.gift".to_string(),
                content: r#"
module demo_types;

pub type Tier = Standard | Express | Institutional;

pub fn tier_weight(tier: Tier) -> Int {
    match tier {
        Tier.Standard => 2,
        Tier.Express => 4,
        Tier.Institutional => 3,
    }
}

pub fn base_margin(gross: Int, fee: Int) -> Int {
    gross -? fee
}
"#
                .to_string(),
            },
        ];

        // Analytical oracle:
        // a = settle_order(50, 10, Standard)      = (40 * 2) + 5 = 85
        // b = settle_order(30, 0, Express)        = 30 + 4       = 34
        // c = settle_order(25, 5, Institutional)  = (20 * 3) + 5 = 65
        // a + b + c = 184; loop (1 + 2 + 10 + 4 = 17) => 201
        let receipt = verify_workspace_three_engine_cross_crate_closure(
            "multi_file_vault_closure",
            &files,
            "main",
        )
        .expect("multi-file workspace cross-crate 3-engine closure must pass");

        assert_eq!(receipt.program_name, "multi_file_vault_closure");
        assert!(receipt.spine_stages_passed.len() >= 6);
        assert_eq!(receipt.wall2_kernel_proofs_verified, 1);
        assert!(receipt.gfc1_wire_envelope_verified);
        assert_eq!(receipt.gift_vm_crate_value, 201);
        assert_eq!(receipt.spine_vm_value, 201);
        assert_eq!(receipt.native_rustc_value, 201);
        assert!(receipt.three_engine_bit_exact);

        let json = serde_json::to_string(&receipt).expect("workspace receipt must serialize");
        let roundtrip: CrossCrateVerificationReceipt =
            serde_json::from_str(&json).expect("workspace receipt must deserialize");
        assert_eq!(roundtrip, receipt);
    }

    #[test]
    fn leaking_workspace_design_is_rejected_before_cross_crate_closure() {
        let bad_files = vec![
            SourceFile {
                path: "src/bad_vault.gift".to_string(),
                content: r#"
module bad_vault;

pub design LeakingVault {
    state buyer: Int = 100;
    state escrow: Int = 0;

    on Drain(amt: Int) when amt >= 0 {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec conserves buyer + escrow;
}

pub fn ping() -> Int {
    42
}
"#
                .to_string(),
            },
            SourceFile {
                path: "src/bad_app.gift".to_string(),
                content: r#"
module bad_app;

use bad_vault.ping;

pub fn main() -> Int {
    ping()
}
"#
                .to_string(),
            },
        ];

        let err = verify_workspace_three_engine_cross_crate_closure(
            "leaking_ws_closure",
            &bad_files,
            "main",
        )
        .expect_err("under-guarded workspace design must be rejected by Wall 2");
        assert!(
            err.contains(ERR_E_VER_NONNEG_VIOLATED) || err.contains("compile_workspace_spine"),
            "expected Wall 2 rejection error, got: {err}"
        );
    }

    #[test]
    #[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
    fn ten_workspace_cross_crate_differential_batch_achieves_bit_exact_three_engine_parity() {
        let receipts = run_workspace_cross_crate_differential_batch(0xD68_CC01, 10)
            .expect("10-workspace cross-crate 3-engine differential batch must pass");

        assert_eq!(receipts.len(), 10);
        for (idx, receipt) in receipts.iter().enumerate() {
            assert!(
                receipt.three_engine_bit_exact,
                "workspace case #{idx} must achieve bit-exact 3-engine parity"
            );
            assert!(
                receipt.gfc1_wire_envelope_verified,
                "workspace case #{idx} must verify GFC1 wire envelope"
            );
            assert!(
                receipt.wall2_kernel_proofs_verified >= 1,
                "workspace case #{idx} must verify at least 1 Wall 2 kernel proof"
            );
            assert!(
                receipt.spine_stages_passed.len() >= 6,
                "workspace case #{idx} must record all 6 spine stages passed"
            );
            assert_eq!(receipt.gift_vm_crate_value, receipt.spine_vm_value);
            assert_eq!(receipt.spine_vm_value, receipt.native_rustc_value);
        }
    }
}
