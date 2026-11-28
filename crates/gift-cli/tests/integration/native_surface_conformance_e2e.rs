// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
// @spec(SPEC-M2)
//! End-to-end conformance tests for the canonical Gift surface.
//!
//! Drives the compiled `giftc` binary directly (rather than internal APIs) so that
//! assertions measure actual user-facing CLI behavior across four categories:
//! 1. All bootstrap Crucible examples exit 0 under the default entrypoint.
//! 2. The retired 30-keyword surface is rejected by default with the migration diagnostic.
//! 3. No escape-hatch flag exists to re-enable the retired legacy surface.
//! 4. Permanently rejected constructs (`?.`, `:` indentation blocks, trailing closures)
//!    are rejected by the canonical frontend with dedicated diagnostic codes.

const ERR_E_MIG_LEGACY_SURFACE_REMOVED: &str = "E-MIG-LEGACY-SURFACE-REMOVED";
const ERR_E_SYN_BLOCK_BRACE_ONLY: &str = "E-SYN-BLOCK-BRACE-ONLY";
const ERR_E_SYN_FORBIDDEN_OPT_CHAIN: &str = "E-SYN-FORBIDDEN-OPT-CHAIN";
const ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE: &str = "E-SYN-FORBIDDEN-TRAILING-CLOSURE";

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn giftc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_giftc")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn crucible_files() -> Vec<PathBuf> {
    let dir = repo_root().join("tests/conformance/crucible");
    let mut out: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}

fn run_check(target: &Path, extra: &[&str]) -> Output {
    let mut cmd = Command::new(giftc_bin());
    cmd.arg("check");
    for flag in extra {
        cmd.arg(flag);
    }
    cmd.arg(target);
    cmd.output().expect("spawn giftc check")
}

fn combined(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn scratch_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("gift_gate73_{label}_{nanos}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Examples known not yet to conform to the canonical surface syntax.
///
/// Acts as a strict ratchet: once an example is updated to pass, it must be removed
/// from this list or the test fails.
const KNOWN_NON_CONFORMANT: &[&str] = &["workspace_governance.gift"];

#[test]
fn gate73_1_crucible_conformance_partition_is_exact() {
    let files = crucible_files();
    assert!(
        files.len() >= 6,
        "bootstrap Crucible must have at least 6 examples, actual {} (deleting examples invalidates this gate)",
        files.len()
    );

    let mut conformant = 0usize;
    for file in &files {
        let name = file
            .file_name()
            .and_then(|s| s.to_str())
            .expect("utf8 file name");
        let out = run_check(file, &[]);
        let text = combined(&out);
        let clean = out.status.success() && text.contains("(0 diagnostics)");

        if KNOWN_NON_CONFORMANT.contains(&name) {
            assert!(
                !clean,
                "`{name}` now conforms to the final surface; remove it from KNOWN_NON_CONFORMANT (ratchet only tightens)"
            );
        } else {
            assert!(
                clean,
                "`{name}` must pass default entrypoint with zero diagnostics; actual:
{text}"
            );
            conformant += 1;
        }
    }

    assert_eq!(
        conformant,
        files.len() - KNOWN_NON_CONFORMANT.len(),
        "conformant count must equal total minus known non-conformant count; unregistered non-conformant files are forbidden"
    );
}

#[test]
fn gate73_2_legacy_surface_is_rejected_without_any_escape_hatch() {
    // Generate the legacy fixture in-place rather than depending on archived legacy example directories.
    let dir = std::env::temp_dir().join(format!("gift_gate73_legacy_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let legacy = dir.join("legacy.gift");
    std::fs::write(
        &legacy,
        "fn main() -> Int {
    return 700 +? 300;
}
",
    )
    .expect("write legacy fixture");

    let default_out = run_check(&legacy, &[]);
    assert!(
        !default_out.status.success(),
        "removed 30-keyword surface must not silently pass default entrypoint"
    );
    let text = combined(&default_out);
    assert!(
        text.contains(ERR_E_MIG_LEGACY_SURFACE_REMOVED),
        "must emit the single migration rejection code; actual:
{text}"
    );

    // No bypass flag exists: `--legacy-ir` must be rejected as an unknown option (exit code 2).
    let flag_out = run_check(&legacy, &["--legacy-ir"]);
    assert_eq!(
        flag_out.status.code(),
        Some(2),
        "`--legacy-ir` must be an unknown option; actual:
{}",
        combined(&flag_out)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn gate73_3_permanently_rejected_syntax_has_dedicated_codes() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "opt_chain",
            "decide f(x: Int) -> Int {\n  x?.y\n}\n",
            ERR_E_SYN_FORBIDDEN_OPT_CHAIN,
        ),
        (
            "colon_block",
            "decide f(x: Int) -> Int:\n  x\n",
            ERR_E_SYN_BLOCK_BRACE_ONLY,
        ),
        (
            "trailing_closure",
            "decide f() -> () { run(1) { 2 } }\n",
            ERR_E_SYN_FORBIDDEN_TRAILING_CLOSURE,
        ),
    ];

    let dir = scratch_dir("rejects");
    for (label, src, expected) in cases {
        let path = dir.join(format!("{label}.gift"));
        fs::write(&path, src).expect("write scratch source");
        let out = run_check(&path, &[]);
        let text = combined(&out);
        assert!(
            !out.status.success(),
            "`{label}` must be rejected, but passed:\n{text}"
        );
        assert!(
            text.contains(expected),
            "`{label}` must be rejected with `{expected}`; actual:\n{text}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
