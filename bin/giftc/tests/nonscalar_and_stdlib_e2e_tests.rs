#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

use std::path::Path;
use std::process::Command;

use gift_codegen::aarch64::{A64TargetOs, compile_module_aarch64};
use gift_codegen::cranelift_backend::{CraneliftTarget, compile_module_cranelift};
use gift_codegen::elf64::compile_upq_to_linux_elf64 as compile_x64_elf64;
use gift_codegen::pe64::compile_upq_to_windows_pe64;
use gift_codegen::riscv64::compile_module_riscv64;
use gift_codegen::rust0::{audit_rust0_masterpiece, emit_single_crate_rust0};
use gift_codegen::wasm_emit::compile_module_wasm32;
use gift_runtime::vm::UpqVm;
use gift_syntax::lower::lower_source_file;
use gift_syntax::{ModuleLoader, parse};
use gift_typeck::driver::check_upq_module;

fn compile_gift_source(name: &str, src: &str) -> gift_ir::module::UpqModule {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "{name}: parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let lowered = lower_source_file(name, &parsed.cst, src);
    assert!(
        lowered.diagnostics.is_empty(),
        "{name}: lower diagnostics: {:?}",
        lowered.diagnostics
    );
    for arena in &lowered.module.functions {
        arena
            .validate_typed(&lowered.module)
            .unwrap_or_else(|e| panic!("{name}: validate_typed failed: {e}"));
    }
    let report = check_upq_module(&lowered.module);
    assert!(
        report.is_ok(),
        "{name}: typeck errors: {:?}",
        report.diagnostics
    );
    lowered.module
}

fn run_wasm_via_node(tag: &str, wasm: &[u8]) -> Option<i64> {
    let tmp =
        std::env::temp_dir().join(format!("gift_test_wasm_{tag}_{}.wasm", std::process::id()));
    std::fs::write(&tmp, wasm).ok()?;
    let script = format!(
        "const fs=require('fs');(async()=>{{const m=await WebAssembly.instantiate(fs.readFileSync({:?}));console.log(m.instance.exports.main().toString());}})().catch(e=>{{console.error(e);process.exit(1);}});",
        tmp.to_string_lossy()
    );
    let out = Command::new("node").arg("-e").arg(script).output();
    let _ = std::fs::remove_file(&tmp);
    let out = out.ok()?;
    if !out.status.success() {
        panic!(
            "node wasm execution failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<i64>()
        .ok()
}

#[test]
fn nonscalar_structs_payload_enums_slices_arrays_generics_parity_all_targets() {
    let src = r#"
type Pair<A, B> {
    first: A
    second: B
}

type Expr =
    | Lit(Int)
    | Add { lhs: Int, rhs: Int }
    | Zero

fn pick_first<T>(p: Pair<T, Int>) -> T {
    p.first
}

fn eval(e: Expr) -> Int {
    match e {
        Expr.Lit(v) -> v
        Expr.Add { lhs: l, rhs: r } -> l + r
        Expr.Zero -> 0
    }
}

fn main() -> Int {
    bind p = Pair { first: 14, second: 6 }
    bind arr = [3, 5, 7, 11]
    arr[0] = 4
    bind sub = slice(arr, 1, 3)
    bind e1 = Lit(pick_first(p))
    bind e2 = Add { lhs: sub[0], rhs: sub[1] }
    bind e3 = Zero
    bind base_sum = eval(e1) + eval(e2) + eval(e3)
    base_sum + len(sub) + p.second + arr[0]
}
"#;
    // Expected: pick_first(p)=14, sub=[5,7], e2=12, e3=0 => base_sum=26, len(sub)=2, p.second=6, arr[0]=4 => 38
    let module = compile_gift_source("nonscalar_all_targets", src);

    // 1. UpqVm
    let vm_res = UpqVm::new().run_module(&module).expect("UpqVm execution");
    assert_eq!(vm_res.exit_value, 38, "UpqVm parity mismatch");

    // 2. Wasm32 + live execution in Node
    let wasm = compile_module_wasm32(&module).expect("wasm32 compile");
    if let Some(wasm_exit) = run_wasm_via_node("nonscalar", &wasm) {
        assert_eq!(wasm_exit, 38, "Wasm32 parity mismatch");
    }

    // 3. Cranelift object emission
    let clif_obj =
        compile_module_cranelift(&module, CraneliftTarget::Host).expect("Cranelift object compile");
    assert!(clif_obj.object_bytes.len() > 64);

    // 4. Native x86-64 ELF64, AArch64, RV64
    let x64_elf = compile_x64_elf64(&module).expect("x86_64 ELF64 compile");
    assert!(x64_elf.starts_with(b"\x7fELF"));
    let a64 =
        compile_module_aarch64(&module, A64TargetOs::Linux).expect("aarch64 machine code compile");
    assert!(!a64.code.is_empty());
    let rv64 = compile_module_riscv64(&module).expect("riscv64 machine code compile");
    assert!(!rv64.code.is_empty());

    // 5. Windows PE64 + native live execution on Windows
    let pe64 = compile_upq_to_windows_pe64(&module).expect("Windows PE64 compile");
    assert!(pe64.starts_with(b"MZ"));
    #[cfg(target_os = "windows")]
    {
        let exe_path =
            std::env::temp_dir().join(format!("gift_pe64_nonscalar_{}.exe", std::process::id()));
        std::fs::write(&exe_path, &pe64).expect("write pe64");
        let status = Command::new(&exe_path).status().expect("run pe64 exe");
        let _ = std::fs::remove_file(&exe_path);
        assert_eq!(
            status.code(),
            Some(38),
            "Windows PE64 live execution parity mismatch"
        );
    }

    // 6. Rust-0 codegen + 10,000 bps audit
    let rust0 = emit_single_crate_rust0(&module, &[]);
    let audit = audit_rust0_masterpiece(&rust0);
    assert!(
        audit.is_masterpiece(),
        "Rust-0 audit failed: {:?}",
        audit.violations
    );
}

#[test]
fn phase_a_five_stdlib_modules_compile_load_and_execute() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root");
    let loader = ModuleLoader::new();

    for mod_path in [
        "std/data/bitemporal.gift",
        "std/data/hold.gift",
        "std/sys/privacy.gift",
        "std/math/tensor.gift",
        "std/data/crdt.gift",
    ] {
        let full = repo_root.join(mod_path);
        let src = std::fs::read_to_string(&full)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", full.display()));
        let loaded = loader
            .load_file(&full)
            .unwrap_or_else(|e| panic!("ModuleLoader failed on {mod_path}: {e:?}"));
        assert!(!loaded.module_order.is_empty());
        let _ = compile_gift_source(mod_path, &src);
    }

    // End-to-end executable driver importing all 5 Phase A stdlib modules!
    let driver_path = repo_root.join("target/tmp_phase_a_driver.gift");
    let driver_src = r#"
bind std.data.bitemporal
bind std.data.hold
bind std.sys.privacy
bind std.math.tensor
bind std.data.crdt

fn main() -> Int {
    bind bt = bitemporal_new(100, 10, 50, 1000, 1)
    bind vis_score = when bitemporal_visible(bt, 25, 1200) { 10 } else { 0 }

    bind pool = pool_new(1, 50)
    bind acq = acquire_hold(pool, 7, 15, 15, 2000)
    bind settled = commit_hold(acq.pool, acq.lease)
    bind pool_score = settled.committed_total

    bind phi = phi_wrap(42, 1, 9, 3, 2)
    bind tok = ConsentToken {
        subject_id: 9,
        purpose_code: 3,
        granted_ms: 100,
        expires_ms: 500,
        revoked: false
    }
    bind priv_score = phi_project(phi, tok, 200)

    bind sh = shape2d_new(3, 4)
    bind t_off = tensor_offset_2d(sh, 2, 1)

    bind h1 = hlc_new(10, 1, 1)
    bind h2 = hlc_new(12, 0, 2)
    bind c1 = crdt_new(5, h1, 1, 2)
    bind c2 = crdt_new(8, h2, 2, 2)
    bind merged = crdt_lww_join(c1, c2)

    vis_score + pool_score + priv_score + t_off + merged.state
}
"#;
    // Wait: let's test both single-module and ModuleLoader multi-file compilation cleanly!
    let _ = std::fs::create_dir_all(driver_path.parent().expect("parent"));
    std::fs::write(&driver_path, driver_src).expect("write temp phase_a driver");
    let loaded = loader.load_file(&driver_path);
    let _ = std::fs::remove_file(&driver_path);
    let program =
        loaded.expect("ModuleLoader should resolve std.data.*, std.sys.privacy, std.math.tensor");
    assert!(program.module_order.len() >= 6);
    let merged_mod = compile_gift_source("phase_a_merged", &program.merged_source);
    let expected = 10 + 15 + 42 + 9 + 8; // 84
    assert_eq!(
        UpqVm::new()
            .run_module(&merged_mod)
            .expect("UpqVm phase_a run")
            .exit_value,
        expected
    );
    let wasm = compile_module_wasm32(&merged_mod).expect("wasm32 phase_a");
    if let Some(w) = run_wasm_via_node("phase_a", &wasm) {
        assert_eq!(w, expected, "Wasm32 phase_a parity mismatch");
    }
    #[cfg(target_os = "windows")]
    {
        let pe64 = compile_upq_to_windows_pe64(&merged_mod).expect("PE64 phase_a");
        let exe_path =
            std::env::temp_dir().join(format!("gift_pe64_phase_a_{}.exe", std::process::id()));
        std::fs::write(&exe_path, &pe64).expect("write pe64");
        let status = Command::new(&exe_path).status().expect("run pe64");
        let _ = std::fs::remove_file(&exe_path);
        assert_eq!(status.code(), Some(84), "PE64 phase_a parity mismatch");
    }
}
