// SPDX-License-Identifier: MPL-2.0
//! Multi-target codegen (`elf64`, `pe64`, `aarch64`, `macho64`, `riscv64`, `wasm`, `spirv`,
//! `rust0`, `cranelift`), C-shim linking, workspace ejection, and IR inspection helpers for `giftc`.

#![forbid(unsafe_code)]

use crate::causal_export::{
    CausalVerifyInfo, OptDeltaSnapshot, export_causal_quadruple_jsonl, format_llm_compact_ok,
    sha256_hex,
};
use gift_codegen::aarch64::emit_elf64_aarch64;
use gift_codegen::elf64::compile_upq_to_linux_elf64;
use gift_codegen::macho64::emit_macho64_aarch64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::persisted_cps_emit::{CpsEmitConfig, analyze_live_across_yield};
use gift_codegen::regalloc::ALLOCATABLE_REGS;
use gift_codegen::riscv64::emit_elf64_riscv64;
use gift_codegen::rust0_masterpiece::{
    VerifiedRangeCert, audit_rust0_masterpiece, emit_masterpiece_rust0, emit_single_crate_rust0,
};
use gift_codegen::sota_wheels_synth::plan_zone_c_wheels;
use gift_codegen::spirv_emit::{compile_module_spirv, validate_spirv_binary};
use gift_codegen::ssa_graph_color::allocate_registers_irc;
use gift_codegen::wasm_emit::{compile_module_wasm32, validate_wasm_binary};
use gift_ir::egraph::{EGraphConfig, optimize_module_egraph};
use gift_ir::ipo_inliner::{IpoConfig, inline_small_callees};
use gift_ir::liveness_layout::plan_pettis_hansen_layout;
use gift_ir::module::UpqModule;
use gift_ir::pass_manager::{PassPipelineConfig, run_unified_pipeline};
use gift_ir::polyhedral_vec::plan_slp_vectorization;
use gift_ir::sccp_gvn_licm::optimize_module_sccp_gvn;
use gift_ir::sea_of_nodes_gcm::apply_gcm_to_module;
use gift_runtime::diff_oracle::run_vm_differential;
use gift_verify::range_cert::derive_verified_ranges;
use std::env;
use std::fs;
use std::path::{self, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::commands::parse_bindgen_lang;
use crate::render::{VERSION, format_link_summary};
use crate::{
    compile_frontend, compile_frontend_with_mode, first_positional, flag_value, has_flag,
    load_and_compile, read_source, sha256_bytes, verify_module, write_file,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum BuildTarget {
    Elf64,
    Pe64,
    Aarch64Elf64,
    Aarch64Macho64,
    Riscv64Elf64,
    Wasm,
    Spirv,
    Rust0,
    CraneliftX64,
    CraneliftA64,
    CraneliftRv64,
    CraneliftExe,
}

const TARGET_TABLE: &[(BuildTarget, &[&str], &str, &str)] = &[
    (
        BuildTarget::Elf64,
        &["elf64", "linux-x86_64"],
        "a.out",
        "Linux x86-64 ELF64",
    ),
    (
        BuildTarget::Pe64,
        &["pe64", "win64"],
        "a.exe",
        "Windows x86-64 PE64",
    ),
    (
        BuildTarget::Aarch64Elf64,
        &["aarch64", "aarch64-elf64", "linux-aarch64"],
        "a.aarch64.out",
        "Linux AArch64 ELF64",
    ),
    (
        BuildTarget::Aarch64Macho64,
        &["aarch64-macho64", "macho64", "macos-arm64"],
        "a.macho64",
        "macOS ARM64 Mach-O64",
    ),
    (
        BuildTarget::Riscv64Elf64,
        &["riscv64-elf64", "riscv64", "rv64"],
        "a.riscv64.out",
        "Linux RISC-V 64 ELF64",
    ),
    (
        BuildTarget::Wasm,
        &["wasm", "wasm32"],
        "a.wasm",
        "Wasm32 1.0",
    ),
    (
        BuildTarget::Spirv,
        &["spirv", "spv"],
        "a.spv",
        "SPIR-V 1.6 Compute",
    ),
    (
        BuildTarget::Rust0,
        &["rust0"],
        "a_rust0.rs",
        "Idiomatic Rust-0",
    ),
    (
        BuildTarget::CraneliftX64,
        &["cranelift", "cranelift-x86_64"],
        "a.cranelift.o",
        "Cranelift x86-64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftA64,
        &["cranelift-aarch64"],
        "a.cranelift.a64.o",
        "Cranelift AArch64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftRv64,
        &["cranelift-riscv64"],
        "a.cranelift.rv64.o",
        "Cranelift RISC-V 64 ELF64 Object",
    ),
    (
        BuildTarget::CraneliftExe,
        &["cranelift-exe"],
        "a.cranelift.out",
        "Cranelift Native Executable",
    ),
];

impl BuildTarget {
    pub(crate) fn from_str(s: &str) -> Option<Self> {
        TARGET_TABLE.iter().find(|t| t.1.contains(&s)).map(|t| t.0)
    }
    pub(crate) const fn default_output(self) -> &'static str {
        TARGET_TABLE[self as usize].2
    }
    pub(crate) const fn label(self) -> &'static str {
        TARGET_TABLE[self as usize].3
    }
}

struct SupremeOptStats {
    ipo_inlined: usize,
    sccp_changes: usize,
    gvn_eliminated: usize,
    egraph_rewrites: usize,
    gcm_hoisted: usize,
    gcm_sunk: usize,
    slp_packs: usize,
    slp_lanes: usize,
    folded_constants: usize,
    dce_eliminated: usize,
}

pub(crate) fn parse_build_target(rest: &[String]) -> Result<BuildTarget, String> {
    if let Some(raw) = flag_value(rest, "--target") {
        return BuildTarget::from_str(&raw)
            .ok_or_else(|| format!("unknown build target `{raw}` (expected elf64, cranelift, cranelift-exe, pe64, aarch64, aarch64-elf64, riscv64, macho64, wasm, or spirv)"));
    }
    Ok(if has_flag(rest, "--wasm") {
        BuildTarget::Wasm
    } else {
        BuildTarget::Elf64
    })
}

fn run_supreme_opt_stats(module: &mut UpqModule) -> SupremeOptStats {
    let ipo = inline_small_callees(module, IpoConfig::default());
    let sg = optimize_module_sccp_gvn(module);
    let eg = optimize_module_egraph(module, EGraphConfig::default());
    let gcm = apply_gcm_to_module(module);
    let (mut slp_packs, mut slp_lanes) = (0usize, 0usize);
    for func in &module.functions {
        let packs = plan_slp_vectorization(func);
        slp_packs = slp_packs.saturating_add(packs.len());
        for pack in &packs {
            slp_lanes = slp_lanes.saturating_add(pack.width.lanes());
        }
    }
    let dce = run_unified_pipeline(
        module,
        PassPipelineConfig {
            enable_dce: true,
            ..PassPipelineConfig::none()
        },
    );
    SupremeOptStats {
        ipo_inlined: ipo.inlined_calls,
        sccp_changes: sg.sccp.total_changes(),
        gvn_eliminated: sg.gvn.eliminated_expressions,
        egraph_rewrites: eg.nodes_rewritten,
        gcm_hoisted: gcm.hoisted_out_of_loops,
        gcm_sunk: gcm.sunk_into_branches,
        slp_packs,
        slp_lanes,
        folded_constants: sg.sccp.folded_constants + sg.sccp.folded_phis,
        dce_eliminated: dce.dce_eliminated,
    }
}

pub(crate) fn run_supreme_opt_pipeline(module: &mut UpqModule) -> String {
    let s = run_supreme_opt_stats(module);
    format!(
        "opt: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, slp_packs={}, folded={}, dce={}",
        s.ipo_inlined,
        s.sccp_changes,
        s.gvn_eliminated,
        s.egraph_rewrites,
        s.gcm_hoisted,
        s.slp_packs,
        s.folded_constants,
        s.dce_eliminated
    )
}

fn collect_range_certs(module: &UpqModule) -> Vec<VerifiedRangeCert> {
    derive_verified_ranges(module)
        .ranges
        .into_iter()
        .map(|r| VerifiedRangeCert {
            node_id: r.node_id,
            min: r.min,
            max: r.max,
            proof_cert_id: r.proof_cert_id,
        })
        .collect()
}

pub(crate) fn emit_target_bytes(
    target: BuildTarget,
    module: &UpqModule,
) -> Result<Vec<u8>, String> {
    match target {
        BuildTarget::Elf64 => compile_upq_to_linux_elf64(module),
        BuildTarget::Pe64 => compile_upq_to_windows_pe64(module),
        BuildTarget::Aarch64Elf64 => {
            emit_elf64_aarch64(module).map_err(|e| format!("aarch64 elf64 error: {e}"))
        }
        BuildTarget::Aarch64Macho64 => {
            emit_macho64_aarch64(module).map_err(|e| format!("aarch64 macho64 error: {e}"))
        }
        BuildTarget::Riscv64Elf64 => {
            emit_elf64_riscv64(module).map_err(|e| format!("riscv64 elf64 error: {e}"))
        }
        BuildTarget::Spirv => {
            let spv = compile_module_spirv(module).map_err(|e| format!("spirv emit error: {e}"))?;
            validate_spirv_binary(&spv).map_err(|e| format!("spirv validation error: {e}"))?;
            Ok(spv)
        }
        BuildTarget::Wasm => {
            let wasm =
                compile_module_wasm32(module).map_err(|e| format!("wasm32 emit error: {e}"))?;
            validate_wasm_binary(&wasm).map_err(|e| format!("wasm32 validation error: {e}"))?;
            Ok(wasm)
        }
        BuildTarget::Rust0 => {
            Ok(emit_single_crate_rust0(module, &collect_range_certs(module)).into_bytes())
        }
        BuildTarget::CraneliftX64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::X86_64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftA64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::AArch64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftRv64 => gift_codegen::cranelift_backend::compile_module_cranelift(
            module,
            gift_codegen::cranelift_backend::CraneliftTarget::Riscv64Linux,
        )
        .map(|r| r.object_bytes),
        BuildTarget::CraneliftExe => {
            gift_codegen::cranelift_backend::compile_module_cranelift_executable_obj(module)
        }
    }
}

const CRANELIFT_C_SHIM: &str = r#"#include <stdio.h>
extern long long gift_entry_main(void);
void __gift_print_i64(long long v) { printf("%lld\n", v); }
int main(void) { return (int)(gift_entry_main() & 0xFF); }
"#;

struct LinkWorkspace(PathBuf);

impl LinkWorkspace {
    fn create(output_dir: &Path) -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let pid = std::process::id();
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        // Creation is exclusive. An old or pre-created entry never grants permission to use it.
        for _ in 0..16 {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let workspace = output_dir.join(format!(".giftc-link-{pid}-{seq}"));
            match builder.create(&workspace) {
                Ok(()) => return Ok(Self(workspace)),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "could not allocate a fresh linker workspace",
        ))
    }
}

impl Drop for LinkWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn link_cranelift_executable(obj_bytes: &[u8], out_path: &str) -> Result<usize, String> {
    let cc = env::var("CC")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| String::from("cc"));
    // Rust can implicitly start cmd.exe when a batch file is selected as the program.
    #[cfg(windows)]
    if Path::new(cc.trim_end_matches(['.', ' ']))
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd"))
    {
        return Err("CC must select a native compiler executable on Windows".into());
    }
    let output_path = path::absolute(out_path)
        .map_err(|e| format!("failed to resolve executable output {out_path}: {e}"))?;
    let output_dir = output_path
        .parent()
        .ok_or_else(|| format!("executable output needs a parent directory: {out_path}"))?;
    let workspace = LinkWorkspace::create(output_dir)
        .map_err(|e| format!("failed to create linker workspace for {out_path}: {e}"))?;
    let obj_path = workspace.0.join("module.o");
    let stub_path = workspace.0.join("entry.c");
    let linked_path = workspace.0.join("linked.exe");

    write_file(&obj_path, obj_bytes)?;
    write_file(&stub_path, CRANELIFT_C_SHIM)?;

    let output = Command::new(&cc)
        .arg(&stub_path)
        .arg(&obj_path)
        .arg("-o")
        .arg(&linked_path)
        .output()
        .map_err(|e| format!("failed to invoke C linker `{cc}` for cranelift-exe: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "C linker `{cc}` failed for cranelift-exe (status {}): {}",
            output.status,
            stderr.trim()
        ));
    }

    let meta = fs::symlink_metadata(&linked_path)
        .map_err(|e| format!("failed to stat linked executable {out_path}: {e}"))?;
    if !meta.is_file() {
        return Err(format!(
            "linker output for {out_path} is not a regular file"
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&linked_path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("failed to chmod +x {out_path}: {e}"))?;
    }
    // The caller's path is a filesystem destination. The linker only sees absolute owned paths.
    fs::rename(&linked_path, &output_path)
        .map_err(|e| format!("failed to publish linked executable {out_path}: {e}"))?;
    Ok(usize::try_from(meta.len()).unwrap_or(usize::MAX))
}

fn emit_gftspan1_traceability_table(src: &str, module: &UpqModule) -> (Vec<u8>, usize) {
    let line_idx = gift_ir::span::LineIndex::new(src);
    let src_hash = sha256_bytes(src.as_bytes());
    let mut records = Vec::new();
    let mut count = 0usize;

    for sig in &module.fn_sigs {
        let (byte_start, byte_end) = module
            .functions
            .iter()
            .find(|f| f.fn_def_id == sig.fn_def_id)
            .and_then(|f| f.debug_spans.first())
            .map_or((0, 0), |ds| (ds.start, ds.end.max(ds.start)));
        let lc = line_idx.line_col(byte_start);
        let sym_bytes = sig.name.as_bytes();
        let sym_len = u16::try_from(sym_bytes.len()).unwrap_or(u16::MAX);
        records.extend_from_slice(&sig.fn_def_id.to_le_bytes());
        records.extend_from_slice(&byte_start.to_le_bytes());
        records.extend_from_slice(&byte_end.to_le_bytes());
        records.extend_from_slice(&lc.line.to_le_bytes());
        records.extend_from_slice(&lc.col_utf16.to_le_bytes());
        records.extend_from_slice(&sym_len.to_le_bytes());
        records.extend_from_slice(&sym_bytes[..usize::from(sym_len)]);
        count = count.saturating_add(1);
    }

    let mut out = Vec::with_capacity(46 + records.len());
    out.extend_from_slice(&gift_ir::span::GFTSPAN1_MAGIC);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(&src_hash);
    out.extend_from_slice(&records);
    (out, count)
}

pub(crate) fn run_build(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["-o", "--target", "--emit-spans"]) else {
        return Ok("giftc: routed subcommand `build` (pass <file.gift> [-o <out>] [--target elf64|cranelift|cranelift-exe|pe64|aarch64-elf64|aarch64-macho64|wasm|rust0] [--wasm] [--no-opt] [--verify-diff] [--emit-spans <path>])".into());
    };
    let target = parse_build_target(rest)?;
    let out_path = flag_value(rest, "-o").unwrap_or_else(|| target.default_output().to_owned());
    let no_opt = has_flag(rest, "--no-opt");
    let (src, mut front) = load_and_compile(input)?;

    if has_flag(rest, "--verify-diff") && !no_opt {
        let diff = run_vm_differential(
            &front.module,
            |m| {
                let _ = run_supreme_opt_pipeline(m);
            },
            "main",
            &[],
            100_000,
        )
        .map_err(|e| format!("differential oracle VM error on {input}: {e}"))?;
        if !diff.bit_exact_match {
            return Err(format!(
                "differential oracle divergence detected on {input}: {}",
                diff.mismatch_reason.unwrap_or_default()
            ));
        }
    }

    let opt_note = if no_opt {
        "opt: disabled".to_owned()
    } else {
        run_supreme_opt_pipeline(&mut front.module)
    };
    let bytes = emit_target_bytes(target, &front.module)?;
    let out_len = if target == BuildTarget::CraneliftExe {
        link_cranelift_executable(&bytes, &out_path)?
    } else {
        write_file(&out_path, &bytes)?;
        bytes.len()
    };

    #[cfg(unix)]
    if matches!(
        target,
        BuildTarget::Elf64
            | BuildTarget::Aarch64Elf64
            | BuildTarget::Aarch64Macho64
            | BuildTarget::Riscv64Elf64
    ) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&out_path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("failed to chmod +x {out_path}: {e}"))?;
    }

    let span_path =
        flag_value(rest, "--emit-spans").unwrap_or_else(|| format!("{out_path}.gftspan1"));
    let (gftspan1_bytes, span_count) = emit_gftspan1_traceability_table(&src, &front.module);
    write_file(&span_path, &gftspan1_bytes)?;

    let link = format_link_summary(&front);
    Ok(format!(
        "giftc build OK (0-rustc): {input} -> {out_path} ({}, {out_len} bytes, {opt_note}{link}, gftspan1={span_path} [{span_count} spans])",
        target.label()
    ))
}

pub(crate) fn run_eject(rest: &[String]) -> Result<String, String> {
    let Some(input) = first_positional(rest, &["--lang", "-o"]) else {
        return Ok(
            "giftc: routed subcommand `eject` (pass [--lang rust] <file.gift> [-o <out_dir>])"
                .into(),
        );
    };
    let lang = parse_bindgen_lang(rest)?;
    let out_dir = flag_value(rest, "-o").unwrap_or_else(|| String::from("ejected_rust0"));
    let (_, mut front) = load_and_compile(input)?;
    let opt_note = run_supreme_opt_pipeline(&mut front.module);
    let verified_ranges = collect_range_certs(&front.module);
    let mut ws = emit_masterpiece_rust0(&front.module, &verified_ranges);

    let wheel_plan = plan_zone_c_wheels(&front.module);
    if has_flag(rest, "--audited-wheels")
        && !wheel_plan.cargo_toml_dependencies.is_empty()
        && let Some(host_toml) = ws.files.get_mut("host_runtime/Cargo.toml")
    {
        host_toml.push_str("# Effect-pruned Tier-3 audited-wheels (Anti-NIH)\n");
        host_toml.push_str(&wheel_plan.cargo_toml_dependencies);
    }

    let core_src = ws
        .files
        .get("core_domain/src/lib.rs")
        .ok_or_else(|| String::from("ejected workspace missing core_domain/src/lib.rs"))?;
    let audit = audit_rust0_masterpiece(core_src);
    if !audit.violations.is_empty() {
        return Err(format!(
            "Rust-0 idiomatic audit failed ({} bps): {:?}",
            audit.score_bps, audit.violations
        ));
    }

    let root = Path::new(&out_dir);
    for (rel, content) in &ws.files {
        let full = root.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
        }
        write_file(&full, content)?;
    }

    Ok(format!(
        "giftc eject OK ({lang}): {input} -> {out_dir}/ ({} files, {} VerifiedRange certs, audit={} bps, {opt_note})",
        ws.files.len(),
        verified_ranges.len(),
        audit.score_bps
    ))
}

pub(crate) fn inspect_module(path: &str, src: &str) -> Result<String, String> {
    let mut front = compile_frontend(path, src)?;
    let opt = run_supreme_opt_stats(&mut front.module);
    let fn_count = front.module.functions.len();
    let node_count: usize = front.module.functions.iter().map(|f| f.node_count()).sum();
    let block_count: usize = front.module.functions.iter().map(|f| f.block_count()).sum();
    let k_regs = ALLOCATABLE_REGS.len();
    let (mut irc_reg, mut irc_tot, mut irc_spills, mut irc_coal, mut irc_act) =
        (0usize, 0usize, 0u64, 0usize, 0usize);
    let (mut ph_fall, mut ph_cold, mut ph_ord) = (0usize, 0usize, 0usize);
    let (mut cps_ready, mut cps_pts, mut cps_fields, mut cps_max_b) =
        (0usize, 0usize, 0usize, 0u32);

    for func in &front.module.functions {
        let irc = allocate_registers_irc(func, k_regs);
        irc_reg = irc_reg.saturating_add(irc.register_assigned);
        irc_tot = irc_tot.saturating_add(irc.total_values);
        irc_spills = irc_spills.saturating_add(u64::from(irc.spill_slots));
        irc_coal = irc_coal.saturating_add(irc.moves_coalesced);
        irc_act = irc_act.saturating_add(irc.actual_spills);

        let layout = plan_pettis_hansen_layout(func);
        ph_fall = ph_fall.saturating_add(layout.fallthrough_edges);
        ph_cold = ph_cold.saturating_add(layout.cold_blocks.len());
        ph_ord = ph_ord.saturating_add(layout.ordered_blocks.len());

        let fn_name = front
            .module
            .find_sig_by_id(func.fn_def_id)
            .map_or("anon", |sig| sig.name.as_str());
        if let Ok(frame) = analyze_live_across_yield(func, &CpsEmitConfig::new(fn_name, 1))
            && frame.liveness_converged
        {
            cps_ready = cps_ready.saturating_add(1);
            cps_pts = cps_pts.saturating_add(frame.suspension_points.len());
            cps_fields = cps_fields.saturating_add(frame.live_fields.len());
            cps_max_b = cps_max_b.max(frame.struct_size_bytes);
        }
    }

    let irc_hit_rate_pct = irc_reg
        .saturating_mul(100)
        .checked_div(irc_tot)
        .unwrap_or(100);
    let verified_ranges = collect_range_certs(&front.module);

    Ok(format!(
        "giftc inspect OK: {path}\n\
         - IR Spine: {fn_count} fn(s), {block_count} block(s), {node_count} UpqNode(s) ({} type(s), {} token(s))\n\
         - Optimizer: ipo_inlined={}, sccp={}, gvn={}, egraph_rewrites={}, gcm_hoisted={}, gcm_sunk={}, slp_packs={} ({} lanes), folded={}, dce={}\n\
         - George-Appel IRC: hit_rate={irc_hit_rate_pct}% ({irc_reg}/{irc_tot} values in {k_regs} regs), spill_slots={irc_spills}, actual_spills={irc_act}, moves_coalesced={irc_coal}\n\
         - Pettis-Hansen Layout: hot_fallthroughs={ph_fall}, cold_blocks_sunk={ph_cold}, ordered_blocks={ph_ord}\n\
         - Compiler-derived ranges (Wall 1): {} range record(s)\n\
         - PersistedCps: {cps_ready}/{fn_count} fn(s) resumable-ready (suspension_points={cps_pts}, live_fields={cps_fields}, max_frame={cps_max_b}B)",
        front.checked_types,
        front.token_count,
        opt.ipo_inlined,
        opt.sccp_changes,
        opt.gvn_eliminated,
        opt.egraph_rewrites,
        opt.gcm_hoisted,
        opt.gcm_sunk,
        opt.slp_packs,
        opt.slp_lanes,
        opt.folded_constants,
        opt.dce_eliminated,
        verified_ranges.len()
    ))
}

pub(crate) fn run_inspect(rest: &[String]) -> Result<String, String> {
    let Some(path) = first_positional(
        rest,
        &["--export-causal-quadruple", "--target", "--decode-spans"],
    ) else {
        return Ok("giftc: routed subcommand `inspect` (pass <file.gift> [--export-causal-quadruple <path|->] [--with-gftspan-sidecar] [--target <arch>] [--llm-compact])".into());
    };
    let src = read_source(path)?;
    if let Some(export_dest) = flag_value(rest, "--export-causal-quadruple") {
        let mut front = compile_frontend(path, &src)?;
        let pre_opt_nodes: usize = front.module.functions.iter().map(|f| f.node_count()).sum();
        let opt = run_supreme_opt_stats(&mut front.module);
        let verify_info = verify_module(&front.module, src.as_bytes(), None)
            .ok()
            .map(|vs| CausalVerifyInfo {
                obligations_total: vs.obligations_proved,
                obligations_proved: vs.obligations_proved,
                gfc3_cert_sha256: sha256_hex(&vs.certificate.bytes),
                gfc3_bytes: vs.certificate.bytes.len(),
                vc_sha256: sha256_hex(&vs.certificate.vc_sha256),
            });
        let target_label =
            flag_value(rest, "--target").unwrap_or_else(|| String::from("x86_64-linux-elf64"));
        let jsonl = export_causal_quadruple_jsonl(
            path,
            &src,
            &front.module,
            pre_opt_nodes,
            OptDeltaSnapshot {
                ipo_inlined: opt.ipo_inlined,
                sccp_changes: opt.sccp_changes,
                gvn_eliminated: opt.gvn_eliminated,
                egraph_rewrites: opt.egraph_rewrites,
                gcm_hoisted: opt.gcm_hoisted,
                gcm_sunk: opt.gcm_sunk,
                slp_packs: opt.slp_packs,
                dce_eliminated: opt.dce_eliminated,
            },
            &target_label,
            VERSION,
            verify_info.as_ref(),
            has_flag(rest, "--with-gftspan-sidecar"),
        );
        if export_dest == "-" {
            return Ok(jsonl);
        }
        write_file(
            &export_dest,
            format!(
                "{jsonl}
"
            ),
        )?;
        let count = jsonl.lines().count();
        return Ok(format!(
            "giftc inspect OK: exported {count} causal quadruple record(s) -> {export_dest}"
        ));
    }
    if has_flag(rest, "--llm-compact") {
        let front = compile_frontend_with_mode(path, &src, true)?;
        return Ok(format_llm_compact_ok(
            "inspect",
            path,
            front.checked_functions,
            front.checked_types,
            front.checked_nodes,
            0,
        ));
    }
    inspect_module(path, &src)
}
