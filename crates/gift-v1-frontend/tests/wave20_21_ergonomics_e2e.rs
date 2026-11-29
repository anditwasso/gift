//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! End-to-end integration tests for Wave 20-21 ergonomics and standard library additions:
//!
//! 1. P-1 surface parsing and canonical pipeline checks for `examples/basics/00_hello_console.gift`
//!    and `examples/basics/11_path_and_json_cli.gift`.
//! 2. Lexer Unicode scalar escapes (`\u{41}`, `\u{1F600}`), escaped braces (`{{`, `}}`),
//!    and UTF-16 surrogate rejection (`\u{D800}`) with canonical error codes.
//! 3. `TotalF64` / `std.float` parsing and bidirectional decimal literal narrowing checks.
//! 4. Disk presence under `std/` and registry registration in `std_module_catalog()` for all
//!    8 Wave 20-21 `std.*` modules.

use std::fs;
use std::path::{Path, PathBuf};

use gift_v1_frontend::canonical_ir::P1CanonicalFrontend;
use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_SYN_LEX_INVALID_ESCAPE;
use gift_v1_frontend::std_prelude_registry::std_module_catalog;
use gift_v1_frontend::unified_check_pipeline::check_p1_canonical_pipeline;
use gift_v1_frontend::unified_cst;
use gift_v1_frontend::unified_lexer::{TokenKind, lex, lex_strict_p1};

const ERR_E_LEX_INVALID_ESCAPE: &str = "E-LEX-INVALID-ESCAPE";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn wave20_21_basics_examples_parse_and_check_clean() {
    let root = repo_root();
    let examples = [
        ("00_hello_console", "examples/basics/00_hello_console.gift"),
        (
            "11_path_and_json_cli",
            "examples/basics/11_path_and_json_cli.gift",
        ),
    ];

    for (module_name, rel_path) in examples {
        let full_path = root.join(rel_path);
        assert!(
            full_path.is_file(),
            "expected example fixture on disk: {}",
            full_path.display()
        );
        let source = fs::read_to_string(&full_path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", full_path.display()));

        let lex_out = lex_strict_p1(&source);
        assert!(
            lex_out.diagnostics.is_empty(),
            "{rel_path} produced strict P-1 lex diagnostics: {:?}",
            lex_out.diagnostics
        );

        let cst = unified_cst::parse(&lex_out.tokens);
        assert!(
            cst.diagnostics.is_empty(),
            "{rel_path} produced CST parse diagnostics: {:?}",
            cst.diagnostics
        );

        let report = check_p1_canonical_pipeline(module_name, &source)
            .unwrap_or_else(|errs| panic!("{rel_path} failed P-1 canonical check: {errs:?}"));
        assert_eq!(report.module_name, module_name);
        assert!(
            !report.lowered_program.functions.is_empty(),
            "{rel_path} must lower at least one function"
        );
    }
}

#[test]
fn wave20_21_lexer_unicode_escapes_braces_and_surrogate_rejection() {
    let valid_ascii = lex_strict_p1(r#""\u{41}""#);
    assert!(
        valid_ascii.diagnostics.is_empty(),
        "valid \\u{{41}} escape must lex cleanly: {:?}",
        valid_ascii.diagnostics
    );
    let tok_a = valid_ascii
        .tokens
        .first()
        .unwrap_or_else(|| panic!("expected StrLit token for \\u{{41}}"));
    assert_eq!(tok_a.kind, TokenKind::StrLit);
    assert_eq!(tok_a.lexeme, "A");

    let valid_emoji = lex_strict_p1(r#""\u{1F600}""#);
    assert!(
        valid_emoji.diagnostics.is_empty(),
        "valid \\u{{1F600}} escape must lex cleanly: {:?}",
        valid_emoji.diagnostics
    );
    let tok_emoji = valid_emoji
        .tokens
        .first()
        .unwrap_or_else(|| panic!("expected StrLit token for \\u{{1F600}}"));
    assert_eq!(tok_emoji.kind, TokenKind::StrLit);
    assert_eq!(tok_emoji.lexeme, "\u{1F600}");

    let escaped_braces = lex_strict_p1(r#""{{key}}: {{val}}""#);
    assert!(
        escaped_braces.diagnostics.is_empty(),
        "escaped braces {{{{ / }}}} must lex cleanly: {:?}",
        escaped_braces.diagnostics
    );
    let tok_braces = escaped_braces
        .tokens
        .first()
        .unwrap_or_else(|| panic!("expected StrLit token for escaped braces"));
    assert_eq!(tok_braces.kind, TokenKind::StrLit);
    assert_eq!(tok_braces.lexeme, "{key}: {val}");

    // UTF-16 surrogate U+D800 must be rejected in both strict P-1 and standard lex modes.
    let bad_strict = lex_strict_p1(r#""\u{D800}""#);
    assert!(
        bad_strict
            .diagnostics
            .iter()
            .any(|d| d.code == ERR_E_SYN_LEX_INVALID_ESCAPE),
        "strict P-1 lexer must reject surrogate \\u{{D800}} with {ERR_E_SYN_LEX_INVALID_ESCAPE}, got: {:?}",
        bad_strict.diagnostics
    );

    let bad_standard = lex(r#""\u{D800}""#);
    assert!(
        bad_standard
            .diagnostics
            .iter()
            .any(|d| d.code == ERR_E_LEX_INVALID_ESCAPE),
        "standard lexer must reject surrogate \\u{{D800}} with {ERR_E_LEX_INVALID_ESCAPE}, got: {:?}",
        bad_standard.diagnostics
    );
}

#[test]
fn wave20_21_total_f64_and_std_float_narrowing_check() {
    let float_std_path = repo_root().join("std/float.gift");
    assert!(
        float_std_path.is_file(),
        "expected std/float.gift on disk: {}",
        float_std_path.display()
    );
    let float_std_src = fs::read_to_string(&float_std_path)
        .unwrap_or_else(|err| panic!("failed to read std/float.gift: {err}"));
    let float_std_lex = lex_strict_p1(&float_std_src);
    assert!(
        float_std_lex.diagnostics.is_empty(),
        "std/float.gift lex diagnostics: {:?}",
        float_std_lex.diagnostics
    );
    let float_std_cst = unified_cst::parse(&float_std_lex.tokens);
    assert!(
        float_std_cst.diagnostics.is_empty(),
        "std/float.gift parse diagnostics: {:?}",
        float_std_cst.diagnostics
    );

    let narrowing_src = r#"
bind std.float.TotalF64

fn scale_weight(input: TotalF64) -> TotalF64 {
  bind base = 1.50d
  base
}

fn main() -> Int {
  bind _scaled = scale_weight(2.25d)
  1
}
"#;
    let lex_out = lex_strict_p1(narrowing_src);
    assert!(
        lex_out.diagnostics.is_empty(),
        "TotalF64 decimal narrowing program lex diagnostics: {:?}",
        lex_out.diagnostics
    );
    let cst = unified_cst::parse(&lex_out.tokens);
    assert!(
        cst.diagnostics.is_empty(),
        "TotalF64 decimal narrowing program parse diagnostics: {:?}",
        cst.diagnostics
    );
    let report = check_p1_canonical_pipeline("total_f64_narrowing", narrowing_src)
        .unwrap_or_else(|errs| panic!("TotalF64 narrowing program failed check: {errs:?}"));
    assert_eq!(report.lowered_program.functions.len(), 2);
}

#[test]
fn wave20_21_eight_std_modules_exist_on_disk_and_in_catalog() {
    let root = repo_root();
    let catalog = std_module_catalog();
    let expected_modules = [
        ("std.console", "std/console.gift"),
        ("std.fs", "std/fs.gift"),
        ("std.float", "std/float.gift"),
        ("std.path", "std/path.gift"),
        ("std.regex", "std/regex.gift"),
        ("std.process", "std/process.gift"),
        ("std.rand", "std/rand.gift"),
        ("std.json", "std/json.gift"),
    ];

    for (module_id, rel_file) in expected_modules {
        assert!(
            catalog.contains(module_id),
            "expected `{module_id}` to be registered in std_module_catalog()"
        );
        let disk_path = root.join(rel_file);
        assert!(
            disk_path.is_file(),
            "expected `{module_id}` source file on disk at {}",
            disk_path.display()
        );
        let content = fs::read_to_string(&disk_path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", disk_path.display()));
        assert!(
            !content.trim().is_empty(),
            "expected non-empty stdlib module at {}",
            disk_path.display()
        );
    }
}

#[test]
fn all_42_std_modules_parse_cleanly_under_p1_cst() {
    let std_dir = repo_root().join("std");
    assert!(
        std_dir.is_dir(),
        "expected std/ directory on disk at {}",
        std_dir.display()
    );

    let mut gift_files: Vec<PathBuf> = fs::read_dir(&std_dir)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", std_dir.display()))
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("gift") {
                Some(path)
            } else {
                None
            }
        })
        .collect();
    gift_files.sort();

    assert!(
        gift_files.len() >= 42,
        "expected at least 42 std/*.gift modules on disk, found {}",
        gift_files.len()
    );

    let frontend = P1CanonicalFrontend::new();
    for path in &gift_files {
        let source = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
        let cst = frontend.parse_p1_cst(&source).unwrap_or_else(|errs| {
            panic!(
                "std module `{}` failed parse_p1_cst with {} diagnostic(s): {errs:?}",
                path.display(),
                errs.len()
            )
        });
        assert!(
            cst.diagnostics.is_empty(),
            "std module `{}` produced CST parse diagnostics: {:?}",
            path.display(),
            cst.diagnostics
        );
    }
}
