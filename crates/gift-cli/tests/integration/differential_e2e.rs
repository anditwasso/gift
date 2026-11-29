// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! Dual-backend differential equivalence tests for the canonical Gift surface.
//!
//! Verification chain (each link must hold independently):
//!
//! 1. Positive programs in `examples/basics/`, `examples/systems/` (all 4), and
//!    `tests/ui/pass/` (all 6) pass default `giftc check` with zero diagnostics.
//! 2. Negative programs in `tests/ui/fail/*.gift` (all 30) each declare explicit
//!    `//~ ERROR <CODE>` directives parsed via `extract_ui_expected_errors`, and
//!    `giftc check` rejects each fixture with the exact declared diagnostic code
//!    (and matching line number when reported in the diagnostic span).
//! 3. Executable positive programs produce the exact same integer result under both
//!    `giftc run` (HIR reference interpreter) and `emit_rust0 -> rustc -> run` (Rust-0 backend).
//!
//! Comparing two independent execution paths catches semantic drift that hand-written
//! reference implementations might share with the source under test.

const ERR_E_CGN_P1_UNSUPPORTED_LOOP_BOUND: &str = "E-CGN-P1-UNSUPPORTED-LOOP-BOUND";
const ERR_E_MIG_LEGACY_SURFACE_REMOVED: &str = "E-MIG-LEGACY-SURFACE-REMOVED";
const ERR_E_VM_EFFECTFUL_ENTRY: &str = "E-VM-EFFECTFUL-ENTRY";

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use gift_cli::{Surface, cmd_check, cmd_run, compile_v24, detect_surface};
use gift_v1_frontend::spine_driver::spine_p1_build_source;
use gift_v1_frontend::unified_direct_lower::{emit_rust0, rename_decide};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect_gift_files(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
}

fn programs() -> Vec<PathBuf> {
    collect_gift_files(&repo_root().join("examples/basics"))
}

fn systems_examples() -> Vec<PathBuf> {
    collect_gift_files(&repo_root().join("examples/systems"))
}

fn ui_pass_programs() -> Vec<PathBuf> {
    collect_gift_files(&repo_root().join("tests/ui/pass"))
}

fn negative_programs() -> Vec<PathBuf> {
    collect_gift_files(&repo_root().join("tests/ui/fail"))
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("<unnamed>")
        .to_string()
}

fn is_negative(path: &Path) -> bool {
    let name = name_of(path);
    name.starts_with("reject_") || name.contains("_reject_")
}

/// Positive fixtures that the dual-backend gate cannot execute, each with the exact
/// reason and the diagnostic that must pin the boundary.
///
/// The gate is deliberately two-sided: excluded fixtures are not silently skipped,
/// they must fail closed with the declared diagnostic instead of emitting ill-formed
/// Rust-0 (`gate74_5` asserts this). Implementing any listed construct makes that test
/// fail, forcing the exclusion table to shrink rather than rot.
struct NonDualBackend {
    file: &'static str,
    reason: &'static str,
    /// Diagnostic the reference interpreter must fail closed with (when the construct
    /// is unhosted or unexecutable in the pure reference VM).
    run_diagnostic: Option<&'static str>,
    /// Diagnostic the Rust-0 codegen must fail closed with (when the construct is outside
    /// the Wall 2 representable subset, e.g. C-15 non-literal loop bounds).
    build_diagnostic: Option<&'static str>,
}

const NON_DUAL_BACKEND: &[NonDualBackend] = &[
    NonDualBackend {
        file: "00_hello_console.gift",
        reason: "effectful `main` (Zone C Console port) has no bound host in the pure reference VM",
        run_diagnostic: Some(ERR_E_VM_EFFECTFUL_ENTRY),
        build_diagnostic: None,
    },
    NonDualBackend {
        file: "03_port_boundary_audit.gift",
        reason: "effectful `main` (Zone C port) has no bound host in the pure reference VM",
        run_diagnostic: Some(ERR_E_VM_EFFECTFUL_ENTRY),
        build_diagnostic: None,
    },
    NonDualBackend {
        file: "09_bounded_dijkstra_zone_a.gift",
        reason: "dynamic non-literal loop bounds (`for remaining > 0 by remaining` / `for edge in edges`) remain outside the Rust-0 Wall 2 subset (C-15); list literals, `verified_index`, and `break`/`continue` are now lowered",
        run_diagnostic: None,
        build_diagnostic: Some(ERR_E_CGN_P1_UNSUPPORTED_LOOP_BOUND),
    },
];

fn non_dual_backend_reason(name: &str) -> Option<&'static str> {
    NON_DUAL_BACKEND
        .iter()
        .find(|entry| entry.file == name)
        .map(|entry| entry.reason)
}

/// Parses `//~ ERROR <CODE>` directives from a negative UI fixture.
///
/// Returns `(target_line, exact_code)` pairs using 1-based line numbers:
/// - A comment-only directive line (`//~ ERROR <CODE>`) targets the immediately following line (`idx + 2`).
/// - An inline trailing directive (`<code...> //~ ERROR <CODE>`) targets the same line (`idx + 1`).
fn extract_ui_expected_errors(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        if let Some((prefix, rest)) = line.split_once("//~ ERROR ") {
            let code = rest.split_whitespace().next().unwrap_or("").trim();
            if !code.is_empty() {
                let target_line = if prefix.trim().is_empty() {
                    idx + 2
                } else {
                    idx + 1
                };
                out.push((target_line, code.to_string()));
            }
        }
    }
    out
}

/// Checks whether `text` contains `code` as a standalone diagnostic code token
/// (not as a loose prefix/substring of a longer code).
fn contains_exact_code(text: &str, code: &str) -> bool {
    let bytes = text.as_bytes();
    let needle = code.as_bytes();
    if needle.is_empty() || needle.len() > bytes.len() {
        return false;
    }
    let mut start = 0usize;
    while let Some(pos) = text[start..].find(code) {
        let abs = start + pos;
        let left_ok =
            abs == 0 || !(bytes[abs - 1].is_ascii_alphanumeric() || bytes[abs - 1] == b'-');
        let end = abs + needle.len();
        let right_ok =
            end == bytes.len() || !(bytes[end].is_ascii_alphanumeric() || bytes[end] == b'-');
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// Extracts a 1-based line number from a single diagnostic line if present
/// (supports both `CODE:line:col:` and `(line:col)` formats).
fn extract_diag_line(diag_line: &str) -> Option<usize> {
    for token in diag_line.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | ',' | ';'));
        let mut triple = trimmed.split(':');
        if let (Some(first), Some(second), Some(third)) =
            (triple.next(), triple.next(), triple.next())
            && (first.starts_with("E-") || first.starts_with("W-"))
            && third.parse::<usize>().is_ok()
            && let Ok(line) = second.parse::<usize>()
            && line > 0
        {
            return Some(line);
        }
        let mut pair = trimmed.split(':');
        if let (Some(l), Some(c), None) = (pair.next(), pair.next(), pair.next())
            && c.parse::<usize>().is_ok()
            && let Ok(line) = l.parse::<usize>()
            && line > 0
        {
            return Some(line);
        }
    }
    None
}

fn assert_diagnostic_matches(name: &str, err: &str, expected_line: usize, expected_code: &str) {
    let matching_lines: Vec<&str> = err
        .lines()
        .filter(|line| contains_exact_code(line, expected_code))
        .collect();
    assert!(
        !matching_lines.is_empty(),
        "negative fixture `{name}` (line {expected_line}) must hit `{expected_code}` exactly; actual diagnostics:\n{err}"
    );
    let reported_lines: Vec<usize> = matching_lines
        .iter()
        .filter_map(|line| extract_diag_line(line))
        .collect();
    if !reported_lines.is_empty() {
        assert!(
            reported_lines.contains(&expected_line),
            "negative fixture `{name}` hit `{expected_code}` on wrong line: expected line {expected_line}, actual {:?}:\n{err}",
            reported_lines
        );
    }
}

#[test]
fn gate74_1_positive_programs_check_clean() {
    let mut basics_checked = 0usize;
    for path in programs() {
        if is_negative(&path) {
            continue;
        }
        basics_checked += 1;
        let out = cmd_check(&path, false);
        assert!(
            out.is_ok(),
            "`examples/basics/{}` must pass default entrypoint with zero diagnostics; actual: {:?}",
            name_of(&path),
            out.err()
        );
    }
    assert!(
        basics_checked >= 8,
        "fewer than 8 positive examples in examples/basics (actual {basics_checked}); gate regressed"
    );

    let systems = systems_examples();
    assert_eq!(
        systems.len(),
        4,
        "examples/systems must include all 4 system-level positive examples (actual {})",
        systems.len()
    );
    for path in &systems {
        let out = cmd_check(path, false);
        assert!(
            out.is_ok(),
            "`examples/systems/{}` must pass default entrypoint with zero diagnostics; actual: {:?}",
            name_of(path),
            out.err()
        );
    }

    let ui_passes = ui_pass_programs();
    assert!(
        ui_passes.len() >= 6,
        "fewer than 6 positive fixtures in tests/ui/pass (actual {}); gate regressed",
        ui_passes.len()
    );
    for path in &ui_passes {
        let out = cmd_check(path, false);
        assert!(
            out.is_ok(),
            "`tests/ui/pass/{}` must pass default entrypoint with zero diagnostics; actual: {:?}",
            name_of(path),
            out.err()
        );
    }
}

#[test]
fn gate74_2_negative_programs_hit_declared_codes() {
    let fixtures = negative_programs();
    assert!(
        fixtures.len() >= 30,
        "fewer than 30 negative fixtures in tests/ui/fail (actual {}); gate regressed",
        fixtures.len()
    );

    for path in &fixtures {
        let name = name_of(path);
        let src = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("failed to read negative fixture `{name}`: {e}"));
        let line_count = src.lines().count();
        let expected = extract_ui_expected_errors(&src);
        assert!(
            !expected.is_empty(),
            "negative fixture `{name}` must declare at least one `//~ ERROR <CODE>` directive"
        );

        let err = cmd_check(path, false)
            .err()
            .unwrap_or_else(|| panic!("negative fixture `{name}` must be rejected, but passed"));

        for (expected_line, expected_code) in &expected {
            assert!(
                *expected_line >= 1 && *expected_line <= line_count,
                "negative fixture `{name}` directive `{expected_code}` target line {expected_line} out of bounds (total lines {line_count})"
            );
            assert_diagnostic_matches(&name, &err, *expected_line, expected_code);
        }
    }
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate74_3_interpreter_and_rust_backend_agree() {
    let sources: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| !is_negative(p))
        .filter(|p| non_dual_backend_reason(&name_of(p)).is_none())
        .collect();
    assert!(
        sources.len() >= 9,
        "fewer than 9 executable positive examples (actual {})",
        sources.len()
    );

    if Command::new("rustc").arg("--version").output().is_err() {
        println!(
            "HONEST-SKIP: rustc not installed locally; skipping dual-backend differential test"
        );
        return;
    }

    let work = std::env::temp_dir().join(format!(
        "gift_gate74_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("create temp dir");

    for path in &sources {
        let name = name_of(path);
        let via_interp = cmd_run(path, 100_000)
            .unwrap_or_else(|e| panic!("`{name}` interpreter execution failed: {e}"));

        let src = fs::read_to_string(path).expect("read source");
        let sanitized_name: String = name
            .trim_end_matches(".gift")
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let crate_name = format!("gate74_{sanitized_name}");
        let exe = work.join(format!("{name}.exe"));

        match detect_surface(&src) {
            Surface::Unified => {
                let (_report, rust_body) = spine_p1_build_source(&crate_name, &src)
                    .unwrap_or_else(|e| panic!("`{name}` P-1 build failed: {e:?}"));
                let lib_rs_content = if rust_body
                    .trim_start()
                    .starts_with("#![forbid(unsafe_code)]")
                {
                    rust_body
                } else {
                    format!("#![forbid(unsafe_code)]\n\n{rust_body}\n")
                };
                let lib_file = work.join(format!("{name}_lib.rs"));
                let rlib_file = work.join(format!("lib{crate_name}.rlib"));
                fs::write(&lib_file, &lib_rs_content).expect("write P-1 Rust-0 library source");

                let compile_lib = Command::new("rustc")
                    .arg("--edition")
                    .arg("2024")
                    .arg("-O")
                    .arg("-D")
                    .arg("warnings")
                    .arg("--crate-type")
                    .arg("lib")
                    .arg("--crate-name")
                    .arg(&crate_name)
                    .arg("-o")
                    .arg(&rlib_file)
                    .arg(&lib_file)
                    .output()
                    .expect("invoke rustc to compile P-1 Rust-0 library");
                assert!(
                    compile_lib.status.success(),
                    "`{name}` P-1 Rust-0 library failed to compile:\n{}",
                    String::from_utf8_lossy(&compile_lib.stderr)
                );

                let call_expr = if lib_rs_content.contains("pub fn gift_main() -> Result<") {
                    format!("{crate_name}::gift_main().unwrap_or_else(|e| panic!(\"{{e:?}}\"))")
                } else if lib_rs_content.contains("pub fn gift_main(") {
                    format!("{crate_name}::gift_main()")
                } else if lib_rs_content.contains("pub fn main() -> Result<") {
                    format!("{crate_name}::main().unwrap_or_else(|e| panic!(\"{{e:?}}\"))")
                } else {
                    format!("{crate_name}::main()")
                };
                let driver_file = work.join(format!("{name}_driver.rs"));
                let driver_src = format!(
                    "#![forbid(unsafe_code)]\n\nfn main() {{\n    println!(\"{{}}\", {call_expr});\n}}\n"
                );
                fs::write(&driver_file, driver_src).expect("write P-1 driver source");

                let compile_bin = Command::new("rustc")
                    .arg("--edition")
                    .arg("2024")
                    .arg("-O")
                    .arg("-D")
                    .arg("warnings")
                    .arg("--crate-name")
                    .arg(format!("{crate_name}_bin"))
                    .arg("--extern")
                    .arg(format!("{crate_name}={}", rlib_file.display()))
                    .arg("-o")
                    .arg(&exe)
                    .arg(&driver_file)
                    .output()
                    .expect("invoke rustc to link P-1 driver");
                assert!(
                    compile_bin.status.success(),
                    "`{name}` P-1 driver failed to compile:\n{}",
                    String::from_utf8_lossy(&compile_bin.stderr)
                );
            }
            _ => {
                let mut module = compile_v24(&name, &src)
                    .unwrap_or_else(|e| panic!("`{name}` compilation failed: {e}"));
                // Rename the program's `main` to avoid colliding with the synthesized harness `fn main()`.
                rename_decide(&mut module, "main", "gift_entry");
                let emitted = emit_rust0(&module);
                let file = work.join(format!("{name}.rs"));
                let program = format!(
                    "#![forbid(unsafe_code)]\n\n{emitted}\nfn main() {{\n    println!(\"{{}}\", gift_entry());\n}}\n"
                );
                fs::write(&file, program).expect("write emitted source");

                let compile = Command::new("rustc")
                    .arg("--edition")
                    .arg("2024")
                    // Filenames starting with digits or containing `.` are invalid crate names; set an explicit crate name.
                    .arg("--crate-name")
                    .arg("gate74_case")
                    .arg("-o")
                    .arg(&exe)
                    .arg(&file)
                    .output()
                    .expect("invoke rustc");
                assert!(
                    compile.status.success(),
                    "`{name}` Rust-0 artifact failed to compile:\n{}",
                    String::from_utf8_lossy(&compile.stderr)
                );
            }
        }

        let run = Command::new(&exe).output().expect("run compiled binary");
        assert!(
            run.status.success(),
            "`{name}` compiled binary execution failed: {:?}",
            run.status
        );
        let text = String::from_utf8_lossy(&run.stdout);
        let backend: i128 = text
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("`{name}` backend emitted non-integer output: {text:?}"));
        assert_eq!(
            via_interp, backend,
            "`{name}` dual-backend mismatch: interpreter {via_interp} vs Rust-0 {backend}"
        );
    }

    let _ = fs::remove_dir_all(&work);
}

/// Pins the declared capability boundary: every fixture excluded from the dual-backend
/// gate must fail closed with its documented diagnostic, never with a generic
/// "unknown helper function" or an invalid-Rust-0 Wall 2 violation.
///
/// When a construct is implemented, this test fails and the exclusion table must shrink —
/// the boundary can only move deliberately.
#[test]
fn gate74_5_declared_exclusions_fail_closed() {
    let basics = repo_root().join("examples/basics");
    for entry in NON_DUAL_BACKEND {
        assert!(
            entry.run_diagnostic.is_some() || entry.build_diagnostic.is_some(),
            "`{}` in NON_DUAL_BACKEND must declare at least one fail-closed run or build diagnostic",
            entry.file
        );
        let path = basics.join(entry.file);
        if let Some(run_code) = entry.run_diagnostic {
            let run_err = cmd_run(&path, 100_000).expect_err(&format!(
                "`{}` is declared non-runnable, but interpreter execution succeeded",
                entry.file
            ));
            assert!(
                contains_exact_code(&run_err, run_code),
                "`{}` must fail closed with `{run_code}` (reason: {}); actual:\n{run_err}",
                entry.file,
                entry.reason
            );
        }

        if let Some(build_code) = entry.build_diagnostic {
            let src = fs::read_to_string(&path).expect("read positive fixture source");
            let build = gift_v1_frontend::spine_driver::spine_p1_build_source(
                "gate74_boundary_probe",
                &src,
            );
            let errs = match build {
                Ok(_) => panic!(
                    "`{}` is declared non-representable in Rust-0, but codegen succeeded; shrink NON_DUAL_BACKEND accordingly",
                    entry.file
                ),
                Err(errs) => errs.join("\n"),
            };
            assert!(
                contains_exact_code(&errs, build_code),
                "`{}` Rust-0 codegen must fail closed with `{build_code}`; actual:\n{errs}",
                entry.file
            );
        }
    }
}

#[test]
fn gate74_4_legacy_surface_is_gone() {
    // The retired 30-keyword surface must be rejected with the dedicated migration diagnostic and no bypass flag.
    let dir = std::env::temp_dir().join(format!("gift_gate74_legacy_{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let file = dir.join("legacy.gift");
    fs::write(&file, "fn main() -> Int {\n    return 1200 +? 1;\n}\n")
        .expect("write legacy fixture");
    let err = cmd_check(&file, false).expect_err("legacy surface must be rejected");
    assert!(
        contains_exact_code(&err, ERR_E_MIG_LEGACY_SURFACE_REMOVED),
        "legacy rejection code must be E-MIG-LEGACY-SURFACE-REMOVED; actual:\n{err}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ui_fail_fixtures_all_declare_and_match_error_directives() {
    let fail_fixtures = negative_programs();
    let mut fail_checked = 0usize;
    for path in &fail_fixtures {
        let name = name_of(path);
        let src = fs::read_to_string(path).expect("read ui fail fixture");
        let line_count = src.lines().count();
        let directives = extract_ui_expected_errors(&src);
        assert!(
            !directives.is_empty(),
            "negative UI fixture `{name}` must declare at least one `//~ ERROR <CODE>` directive"
        );
        for (line, code) in &directives {
            assert!(
                *line >= 1 && *line <= line_count,
                "negative UI fixture `{name}` directive `{code}` targets invalid line {line} (total {line_count})"
            );
            assert!(
                code.starts_with("E-") || code.starts_with("W-"),
                "negative UI fixture `{name}` directive `{code}` must use a canonical diagnostic prefix"
            );
        }
        fail_checked += 1;
    }
    assert!(
        fail_checked >= 30,
        "expected at least 30 negative UI fixtures, found {fail_checked}"
    );

    let pass_fixtures = ui_pass_programs();
    let mut pass_checked = 0usize;
    for path in &pass_fixtures {
        let name = name_of(path);
        let src = fs::read_to_string(path).expect("read ui pass fixture");
        assert!(
            src.lines().any(|l| l.trim() == "//~ PASS"),
            "positive UI fixture `{name}` must declare `//~ PASS`"
        );
        pass_checked += 1;
    }
    assert!(
        pass_checked >= 6,
        "expected at least 6 positive UI fixtures, found {pass_checked}"
    );
    assert!(
        fail_checked + pass_checked >= 36,
        "expected at least 36 total UI fixtures, found {}",
        fail_checked + pass_checked
    );
}
