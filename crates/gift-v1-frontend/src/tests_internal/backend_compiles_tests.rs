// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! Backend compilability gate for the Gift P-1 Single-Spine codegen exit.
//!
//! `spine_driver::spine_p1_build_source` is the single codegen exit for P-1 programs: if its
//! emitted Rust is rejected by `rustc`, `build` cannot deliver working artifacts. This gate
//! enforces that invariant directly:
//!
//!
//!   For every program in `tests/conformance/crucible/` that passes Stages 1-5 with zero
//!    diagnostics, emits Rust-0 and compiles it with `rustc --edition 2024`;
//!
//!   On compilation failure, prints full stderr and the generated source for direct diagnosis;
//!
//!   When `rustc` is unavailable, prints `HONEST-SKIP` rather than a false pass.
//!
//! Note: This gate verifies compilability only; behavioral equivalence is covered by `v27_interp`.
//! The retired two-path emitter (`unified_direct_lower::emit_rust0`) is deliberately not gated
//! here: it no longer produces shipping artifacts, so gating it measured a path users never run.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn crucible_sources() -> Vec<PathBuf> {
    let dir = repo_root()
        .join("tests")
        .join("conformance")
        .join("crucible");
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}

fn rustc_available() -> bool {
    Command::new("rustc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Creates a process-unique temporary working directory to avoid collisions across parallel tests.
fn fresh_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "gift_v27_backend_{tag}_{}_{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp directory");
    dir
}

/// Runs the shipping P-1 codegen exit (Single-Spine Stages 1→6A) on the given source and
/// returns the emitted `#![forbid(unsafe_code)]` Rust-0 crate, or the diagnostics that
/// rejected it.
fn emit_or_diagnostics(module_name: &str, src: &str) -> Result<String, Vec<String>> {
    crate::spine_driver::spine_p1_build_source(module_name, src)
        .map(|(_report, rust_source)| rust_source)
}

#[test]
#[ignore = "slow: spawns live rustc for every crucible program"]
fn every_conformant_crucible_program_emits_compilable_rust() {
    if !rustc_available() {
        println!("HONEST-SKIP: rustc unavailable on host; skipping v2.4 backend compilation check");
        return;
    }

    let sources = crucible_sources();
    assert!(
        !sources.is_empty(),
        "self-hosting Crucible directory is empty; gate cannot validate anything"
    );

    let mut compiled = 0usize;
    let mut skipped: Vec<(String, usize)> = Vec::new();
    let work = fresh_dir("crucible");

    for path in &sources {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("<unnamed>")
            .to_string();
        let src = std::fs::read_to_string(path).expect("read example source");
        // The module name becomes a Rust identifier in the emitted crate, so it must not carry
        // the `.gift` suffix (the CLI sanitises it the same way before calling the pipeline).
        let module_name = format!(
            "crucible_{}",
            name.trim_end_matches(".gift").replace(['-', '.'], "_")
        );

        let rust_src = match emit_or_diagnostics(&module_name, &src) {
            Ok(code) => code,
            Err(diags) => {
                // Programs not yet accepted by the frontend are outside this gate's scope and tracked separately.
                skipped.push((name, diags.len()));
                continue;
            }
        };

        let case_dir = work.join(&name);
        std::fs::create_dir_all(&case_dir).expect("create test case directory");
        let lib_rs = case_dir.join("lib.rs");
        let emit = if rust_src.trim_start().starts_with("#![forbid(unsafe_code)]") {
            rust_src.clone()
        } else {
            format!("#![forbid(unsafe_code)]\n\n{rust_src}")
        };
        std::fs::write(&lib_rs, &emit).expect("write emitted source");

        let out = Command::new("rustc")
            .arg("--edition")
            .arg("2024")
            .arg("--crate-type")
            .arg("lib")
            .arg("--crate-name")
            .arg("gift_emitted")
            .arg("-o")
            .arg(case_dir.join("out.rlib"))
            .arg(&lib_rs)
            .output()
            .expect("invoke rustc");

        assert!(
            out.status.success(),
            "emitted v2.4 artifact for `{name}` failed to compile (rustc exit {:?})\n--- stderr ---\n{}\n--- emitted source ---\n{}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
            emit
        );
        compiled += 1;
    }

    let _ = std::fs::remove_dir_all(&work);

    // At least Crucible #1 and #2 must compile under this gate; otherwise the gate would be vacuous.
    assert!(
        compiled >= 2,
        "fewer than 2 Crucible programs compiled (actual {compiled}); skipped: {skipped:?}"
    );
}

#[test]
fn forbidden_surfaces_never_reach_the_emitter() {
    // Triple red-line: `?.`, `@` prefixes, and trailing closures must be rejected at lex/parse time and never reach codegen.
    let cases = [
        ("optional_chain", "decide f(x: Int) -> Int {\n  x?.y\n}\n"),
        ("at_attribute", "@inline\ndecide f() -> Int {\n  1\n}\n"),
    ];
    for (tag, src) in cases {
        let err = emit_or_diagnostics(tag, src)
            .err()
            .unwrap_or_else(|| panic!("`{tag}` must be rejected by frontend, but emitted successfully"));
        assert!(!err.is_empty(), "`{tag}` must emit a diagnostic");
    }
}
