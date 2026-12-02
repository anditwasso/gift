// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 3) for `giftc` CLI target emission, multifile stdlib, and build sidecars.

use super::compile_frontend;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use crate::build_targets::link_cranelift_executable;
use crate::build_targets::{BuildTarget, emit_target_bytes, parse_build_target};
use gift_runtime::UpqVm;

const SMOKE_42: &str = "fn main() -> I64 {\n  bind x = 20 + 22\n  x\n}\n";

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|&s| s.to_owned()).collect()
}

#[test]
fn build_target_pe64_and_macho64_dispatch_and_emit() {
    assert_eq!(
        parse_build_target(&args(&["--target", "pe64"])),
        Ok(BuildTarget::Pe64)
    );
    assert_eq!(
        parse_build_target(&args(&["--target", "macho64"])),
        Ok(BuildTarget::Aarch64Macho64)
    );
    let front = compile_frontend("target_smoke.gift", SMOKE_42).expect("frontend succeeds");
    let pe = emit_target_bytes(BuildTarget::Pe64, &front.module).expect("pe64 emit");
    assert!(
        pe.len() >= 64 && &pe[0..2] == b"MZ",
        "expected PE64 MZ header"
    );
    let macho =
        emit_target_bytes(BuildTarget::Aarch64Macho64, &front.module).expect("macho64 emit");
    assert!(
        macho.len() >= 32 && macho[0..4] == [0xCF, 0xFA, 0xED, 0xFE],
        "expected Mach-O64 magic"
    );
}

#[test]
fn multifile_stdlib_showcase_links_treeshakes_and_runs() {
    let workspace_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .expect("workspace root")
        .to_path_buf();
    let showcase = workspace_root.join("examples/v1_showcase/05_multifile_stdlib_app.gift");
    if showcase.is_file() {
        let path_str = showcase.to_str().expect("utf8 path");
        let (_, front) = super::load_and_compile(path_str).expect("multifile stdlib compiles");
        assert!(
            front.loaded_modules >= 3,
            "expected entry + std modules, got {}",
            front.loaded_modules
        );
        assert!(
            front.tree_shake.pruned_fns > 0,
            "expected dead stdlib fns pruned"
        );
        let vm_res = UpqVm::new()
            .run_module(&front.module)
            .expect("vm runs multifile app");
        assert!(
            vm_res.exit_value > 0,
            "expected deterministic non-zero exit value, got {}",
            vm_res.exit_value
        );
    }
}

#[test]
fn build_target_cranelift_exe_parses_and_links_native_binary() {
    assert_eq!(
        parse_build_target(&args(&["--target", "cranelift-exe"])),
        Ok(BuildTarget::CraneliftExe)
    );
    assert_eq!(
        BuildTarget::CraneliftExe.default_output(),
        "a.cranelift.out"
    );
    let front = compile_frontend("clif_exe_smoke.gift", SMOKE_42).expect("frontend succeeds");
    let obj = emit_target_bytes(BuildTarget::CraneliftExe, &front.module)
        .expect("cranelift-exe object emit succeeds");
    #[cfg(target_os = "linux")]
    assert!(
        obj.starts_with(b"\x7fELF"),
        "expected ELF64 relocatable object"
    );
    #[cfg(target_os = "macos")]
    assert!(
        obj.starts_with(&[0xCF, 0xFA, 0xED, 0xFE]) || obj.starts_with(&[0xFE, 0xED, 0xFA, 0xCF]),
        "expected Mach-O64 relocatable object"
    );
    #[cfg(target_os = "windows")]
    assert!(
        obj.starts_with(&[0x64, 0x86]) || obj.starts_with(&[0x64, 0xAA]),
        "expected COFF relocatable object"
    );

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let bin_path =
            std::env::temp_dir().join(format!("giftc_clif_exe_test_{}.out", std::process::id()));
        let bin_str = bin_path.to_str().expect("utf8 temp path");
        let linked_size =
            link_cranelift_executable(&obj, bin_str).expect("cc links cranelift-exe native binary");
        assert!(linked_size > 0, "linked native binary must be non-empty");
        let status = std::process::Command::new(&bin_path)
            .status()
            .expect("execute linked binary");
        let _ = std::fs::remove_file(&bin_path);
        assert_eq!(
            status.code(),
            Some(42),
            "native Cranelift executable must exit with 42"
        );
    }
}

#[test]
fn build_emits_gftspan1_traceability_sidecar_and_check_supports_llm_compact() {
    let tmp_dir = std::env::temp_dir().join(format!("giftc_w8_t78_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let src_path = tmp_dir.join("smoke.gift");
    let out_path = tmp_dir.join("smoke.wasm");
    let span_path = tmp_dir.join("smoke.gftspan1");
    let jsonl_path = tmp_dir.join("smoke.causal.jsonl");

    std::fs::write(&src_path, SMOKE_42).expect("write smoke.gift");
    let src_str = src_path.to_str().expect("utf8");
    let out_str = out_path.to_str().expect("utf8");
    let span_str = span_path.to_str().expect("utf8");
    let jsonl_str = jsonl_path.to_str().expect("utf8");

    let check_ok = super::run_check_or_verify(&args(&[src_str, "--llm-compact"]), false)
        .expect("check --llm-compact succeeds");
    assert!(check_ok.starts_with("OK|check|"));

    let verify_ok = super::run_check_or_verify(&args(&[src_str, "--llm-compact"]), true)
        .expect("verify --llm-compact succeeds");
    assert!(verify_ok.starts_with("OK|verify|"));

    let build_msg = super::run_build(&args(&[
        src_str,
        "--target",
        "wasm",
        "-o",
        out_str,
        "--emit-spans",
        span_str,
    ]))
    .expect("build with GFTSPAN1 succeeds");
    assert!(build_msg.contains("gftspan1="));
    let span_bytes = fs_read(&span_path);
    assert!(span_bytes.starts_with(&gift_ir::span::GFTSPAN1_MAGIC));

    let inspect_msg = super::run_inspect(&args(&[src_str, "--export-causal-quadruple", jsonl_str]))
        .expect("inspect --export-causal-quadruple succeeds");
    assert!(inspect_msg.contains("exported"));
    let jsonl = std::fs::read_to_string(&jsonl_path).expect("read causal jsonl");
    assert!(jsonl.contains("gift.causal_quadruple.v1"));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

fn fs_read(p: &std::path::Path) -> Vec<u8> {
    std::fs::read(p).expect("read GFTSPAN1 sidecar")
}
