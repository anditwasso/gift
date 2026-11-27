// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)


//! Dual-backend differential equivalence tests for the canonical Gift surface.
//!
//! Verification chain (each link must hold independently):
//!
//! 1. Positive programs in `examples/basics/` pass default `giftc check` with zero diagnostics.
//! 2. Negative programs in `tests/ui/fail/reject_*.gift` each trigger their exact declared
//!    diagnostic code.
//! 3. Executable positive programs produce the exact same integer result under both
//!    `giftc run` (HIR reference interpreter) and `emit_rust0 -> rustc -> run` (Rust-0 backend).
//!
//! Comparing two independent execution paths catches semantic drift that hand-written
//! reference implementations might share with the source under test.


use std::path::{Path, PathBuf};
use std::process::Command;

use gift_cli::{cmd_check, cmd_run, compile_v24};
use gift_v1_frontend::v27_unified_direct_lower::{emit_rust0, rename_decide};


fn programs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/basics")
}


fn negative_fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/ui/fail")
}


fn negative_programs() -> Vec<PathBuf> {
    let dir = negative_fixtures_dir();
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().and_then(|s| s.to_str()) == Some("gift")
                && name_of(p).starts_with("reject_")
        })
        .collect();
    out.sort();
    out
}


fn programs() -> Vec<PathBuf> {
    let dir = programs_dir();
    let mut out: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("gift"))
        .collect();
    out.sort();
    out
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


/// Maps each negative test filename (all 17 `tests/ui/fail/reject_*.gift` fixtures) to its
/// canonical expected diagnostic code (plus any P-1 surface-validator alias where applicable).
/// Every new negative fixture must be registered here.
const NEGATIVE_CODES: &[(&str, &[&str])] = &[
    ("reject_at_attr.gift", &["E-SYN-NO-AT-ATTR"]),
    ("reject_bidi_trojan.gift", &["E-LEX-BIDI-CONTROL", "E-LEX-UNICODE-GUARD"]),
    ("reject_block_comment.gift", &["E-LEX-NO-BLOCK-COMMENT", "E-SYN-P1-FORBIDDEN-BLOCK-COMMENT"]),
    ("reject_conservation_breach.gift", &["E-INV-CONSERVATION-VIOLATED", "E-INV-ALWAYS-UNPROVEN"]),
    ("reject_duration_unit.gift", &["E-LIT-DURATION-NO-DAYS"]),
    ("reject_metric_cardinality.gift", &["E-OBS-UNBOUNDED-CARDINALITY"]),
    ("reject_non_exhaustive_match.gift", &["E-TYP-NON-EXHAUSTIVE-MATCH"]),
    ("reject_non_idempotent_retry.gift", &["E-REC-RETRY-NON-IDEMPOTENT"]),
    ("reject_optional_chain.gift", &["E-SYN-FORBIDDEN-OPT-CHAIN", "E-SYN-P1-FORBIDDEN-OPT-CHAIN"]),
    (
        "reject_retired_keywords.gift",
        &[
            "E-SYN-EXPECTED-ITEM",
            "E-SYN-UNEXPECTED-TOKEN",
            "E-SYN-P1-FORBIDDEN-LEGACY-DECL",
        ],
    ),
    ("reject_semicolon.gift", &["E-SYN-NO-SEMICOLON", "E-SYN-P1-FORBIDDEN-SEMICOLON"]),
    ("reject_type_mismatch.gift", &["E-TYP-MISMATCH"]),
    ("reject_unbounded_loop.gift", &["E-TOT-UNBOUNDED-LOOP", "E-MIR-P1-UNBOUNDED-LOOP"]),
    ("reject_undeclared_effect.gift", &["E-LOW-UNKNOWN-CALLEE"]),
    ("reject_unknown_type.gift", &["E-TYP-UNKNOWN-TYPE"]),
    (
        "reject_zone_a_effect.gift",
        &[
            "E-EFF-CORE-M0-IMPURE",
            "E-EFF-CAPABILITY-MISSING",
            "E-EFF-UNDECLARED",
        ],
    ),
    ("reject_zone_a_recursive_adt.gift", &["E-ZONEA-RECURSIVE-ADT"]),
];


fn lookup_negative_codes(name: &str) -> Option<&'static [&'static str]> {
    for &(file, codes) in NEGATIVE_CODES {
        if file == name {
            return Some(codes);
        }
    }
    None
}


/// Positive fixtures excluded from execution differential checks (`03` crosses a Zone C port with no bound host in the interpreter).
const NON_EXECUTABLE: &[&str] = &["03_port_boundary_audit.gift"];


#[test]
fn gate74_1_positive_programs_check_clean() {
    let mut positives = 0usize;
    for path in programs() {
        if is_negative(&path) {
            continue;
        }
        positives += 1;
        let out = cmd_check(&path, false);
        assert!(
            out.is_ok(),
            "`{}` 必须零诊断通过默认入口，实际：{:?}",
            name_of(&path),
            out.err()
        );
    }
    assert!(
        positives >= 8,
        "正例不足 8 个（实际 {positives}），门禁已退化"
    );
}


#[test]
fn gate74_2_negative_programs_hit_declared_codes() {
    let mut seen: Vec<String> = Vec::new();
    for path in negative_programs() {
        let name = name_of(&path);
        let expected_codes = lookup_negative_codes(&name)
            .unwrap_or_else(|| panic!("负例 `{name}` 未在 NEGATIVE_CODES 登记"));
        let err = cmd_check(&path, false)
            .err()
            .unwrap_or_else(|| panic!("负例 `{name}` 必须被拒绝，实际通过"));
        let mut matched = false;
        for &expected in expected_codes {
            if err.contains(expected) {
                matched = true;
                break;
            }
        }
        assert!(
            matched,
            "负例 `{name}` 必须命中 {:?}，实际诊断：\n{err}",
            expected_codes
        );
        seen.push(name);
    }
    assert_eq!(
        seen.len(),
        NEGATIVE_CODES.len(),
        "登记的负例与实际文件数不一致：实际 {seen:?}"
    );
}


#[test]
fn gate74_3_interpreter_and_rust_backend_agree() {
    let sources: Vec<PathBuf> = programs()
        .into_iter()
        .filter(|p| !is_negative(p))
        .filter(|p| !NON_EXECUTABLE.contains(&name_of(p).as_str()))
        .collect();
    assert!(
        sources.len() >= 6,
        "可执行正例不足 6 个（实际 {}）",
        sources.len()
    );

    if Command::new("rustc").arg("--version").output().is_err() {
        println!("HONEST-SKIP: 本机无 rustc，无法做双后端对拍");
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
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).expect("创建临时目录");

    for path in &sources {
        let name = name_of(path);
        let via_interp = cmd_run(path, 100_000)
            .unwrap_or_else(|e| panic!("`{name}` 解释执行失败：{e}"));

        let src = std::fs::read_to_string(path).expect("读取源码");
        let mut module = compile_v24(&name, &src).unwrap_or_else(|e| panic!("`{name}` 编译失败：{e}"));
        // Rename the program's `main` to avoid colliding with the synthesized harness `fn main()`.
        rename_decide(&mut module, "main", "gift_entry");
        let emitted = emit_rust0(&module);
        let file = work.join(format!("{name}.rs"));
        let program = format!(
            "#![forbid(unsafe_code)]\n\n{emitted}\nfn main() {{\n    println!(\"{{}}\", gift_entry());\n}}\n"
        );
        std::fs::write(&file, program).expect("写入发射源码");

        let exe = work.join(format!("{name}.exe"));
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
            .expect("调用 rustc");
        assert!(
            compile.status.success(),
            "`{name}` 的 Rust-0 产物无法编译：\n{}",
            String::from_utf8_lossy(&compile.stderr)
        );

        let run = Command::new(&exe).output().expect("运行编译产物");
        assert!(run.status.success(), "`{name}` 编译产物运行失败：{:?}", run.status);
        let text = String::from_utf8_lossy(&run.stdout);
        let backend: i128 = text
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("`{name}` 后端输出非整数：{text:?}"));
        assert_eq!(
            via_interp, backend,
            "`{name}` 双后端结果不一致：解释器 {via_interp} vs Rust-0 {backend}"
        );
    }

    let _ = std::fs::remove_dir_all(&work);
}


#[test]
fn gate74_4_legacy_surface_is_gone() {
    // The retired 30-keyword surface must be rejected with the dedicated migration diagnostic and no bypass flag.
    let dir = std::env::temp_dir().join(format!("gift_gate74_legacy_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("legacy.gift");
    std::fs::write(&file, "fn main() -> Int {\n    return 1200 +? 1;\n}\n").expect("写入 legacy 夹具");
    let err = cmd_check(&file, false)
        .err()
        .expect("legacy 表层必须被拒绝");
    assert!(
        err.contains("E-MIG-LEGACY-SURFACE-REMOVED"),
        "legacy 拒绝码必须为 E-MIG-LEGACY-SURFACE-REMOVED，实际：\n{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}


fn extract_ui_expected_errors(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        if let Some((_, rest)) = line.split_once("//~ ERROR ") {
            let code = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim();
            if !code.is_empty() {
                out.push((idx + 1, code.to_string()));
            }
        }
    }
    out
}

#[test]
fn ui_fail_fixtures_all_declare_and_match_error_directives() {
    let fail_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/ui/fail");
    let entries = fs::read_dir(&fail_dir).expect("read tests/ui/fail directory");
    let mut checked = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("gift") {
            continue;
        }
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        let src = fs::read_to_string(&path).expect("read ui fail fixture");
        let directives = extract_ui_expected_errors(&src);
        assert!(
            !directives.is_empty(),
            "negative UI fixture `{name}` must declare at least one `//~ ERROR <CODE>` directive"
        );
        if name.starts_with("reject_") {
            let mut matched_code: Option<&str> = None;
            for (fname, code) in NEGATIVE_CODES {
                if *fname == name {
                    matched_code = Some(*code);
                    break;
                }
            }
            let expected = matched_code.unwrap_or_else(|| {
                panic!("fixture `{name}` missing from NEGATIVE_CODES")
            });
            assert!(
                directives.iter().any(|(_, c)| c == expected),
                "fixture `{name}` directive `{directives:?}` does not contain expected code `{expected}`"
            );
        }
        checked += 1;
    }
    assert!(checked >= 18, "expected at least 18 negative UI fixtures, found {checked}");
}
