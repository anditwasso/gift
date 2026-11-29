//! @spec(SPEC-M7)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unit and piped-transcript E2E tests for `giftc repl`.

use std::io::Cursor;
use std::process::ExitCode;

use super::{
    DEFAULT_REPL_FUEL, DEFAULT_REPL_SEED, InputCompleteness, ReplOptions, ReplOutput, ReplSession,
    check_input_completeness, run_repl_io,
};

#[test]
fn completeness_handles_balanced_multiline_strings_comments_and_unbalanced_closers() {
    assert_eq!(
        check_input_completeness("1 + 2"),
        InputCompleteness::Complete
    );
    assert_eq!(
        check_input_completeness("fn add(a: Int, b: Int) -> Int {"),
        InputCompleteness::Incomplete
    );
    assert_eq!(
        check_input_completeness("fn add(a: Int, b: Int) -> Int {\n  a + b\n}"),
        InputCompleteness::Complete
    );
    // Braces inside string literals and line comments must not hold the buffer open.
    assert_eq!(
        check_input_completeness("bind s = \"unclosed { brace\" // another {"),
        InputCompleteness::Complete
    );
    // Unclosed string literal remains Incomplete.
    assert_eq!(
        check_input_completeness("bind s = \"unterminated"),
        InputCompleteness::Incomplete
    );
    // Unbalanced closing brace returns Complete immediately so the parser reports an error.
    assert_eq!(check_input_completeness("}"), InputCompleteness::Complete);
}

#[test]
fn session_atomic_rollback_preserves_state_on_syntax_and_type_errors() {
    let mut session = ReplSession::new();
    let ok_fn = "fn double_val(x: Int) -> Int {\n  x + x\n}";
    match session.eval_input(ok_fn) {
        ReplOutput::Value(msg) => assert!(msg.contains("double_val")),
        other => panic!("expected Value on valid fn decl, got: {other:?}"),
    }
    assert_eq!(session.decl_count(), 1);
    assert_eq!(session.cell_seq(), 1);

    // Invalid P-1 syntax (semicolon forbidden) must roll back atomically.
    match session.eval_input("fn broken(x: Int) -> Int { x + 1; }") {
        ReplOutput::Diagnostics(diags) => assert!(!diags.is_empty()),
        other => panic!("expected Diagnostics on invalid P-1 semicolon, got: {other:?}"),
    }
    assert_eq!(session.decl_count(), 1);
    assert_eq!(session.cell_seq(), 1);

    // Subsequent valid expression using `double_val` still works cleanly.
    match session.eval_input("double_val(21)") {
        ReplOutput::Value(msg) => assert!(msg.contains("cell #2 ok")),
        other => panic!("expected Value after rollback, got: {other:?}"),
    }
    assert_eq!(session.cell_seq(), 2);
}

#[test]
fn session_defines_redefines_functions_and_evaluates_cells() {
    let mut session = ReplSession::new();
    assert!(matches!(
        session.eval_input("fn step(x: Int) -> Int {\n  x + 1\n}"),
        ReplOutput::Value(_)
    ));
    assert_eq!(session.decl_count(), 1);

    // Redefining `step` replaces in place (no duplicate declaration).
    assert!(matches!(
        session.eval_input("fn step(x: Int) -> Int {\n  x + 10\n}"),
        ReplOutput::Value(_)
    ));
    assert_eq!(session.decl_count(), 1);
    assert!(session.render_session_source().contains("x + 10"));
    assert!(!session.render_session_source().contains("x + 1\n"));

    match session.eval_input("step(5)") {
        ReplOutput::Value(msg) => assert!(msg.contains("ok")),
        other => panic!("expected Value for redefined fn call, got: {other:?}"),
    }
}

#[test]
fn meta_commands_cover_all_13_commands_and_save_load_roundtrip() {
    let mut session = ReplSession::new();
    assert_eq!(session.fuel_budget(), DEFAULT_REPL_FUEL);
    assert_eq!(session.rng_seed(), DEFAULT_REPL_SEED);

    // :help
    match session.eval_input(":help") {
        ReplOutput::Info(text) => {
            for cmd in [
                ":type", ":effects", ":verify", ":ast", ":ir", ":rust0", ":fuel", ":seed", ":load",
                ":save", ":reset", ":help", ":quit",
            ] {
                assert!(text.contains(cmd), "help missing {cmd}");
            }
        }
        other => panic!("expected Info for :help, got: {other:?}"),
    }

    // :fuel and :seed
    assert!(matches!(
        session.eval_input(":fuel 50000"),
        ReplOutput::Info(_)
    ));
    assert_eq!(session.fuel_budget(), 50_000);
    assert!(matches!(
        session.eval_input(":seed 0xCAFE"),
        ReplOutput::Info(_)
    ));
    assert_eq!(session.rng_seed(), 0xCAFE);
    assert!(matches!(
        session.eval_input(":fuel 0"),
        ReplOutput::Diagnostics(_)
    ));

    // Define a function and test :type, :effects, :verify, :ast, :ir, :rust0
    assert!(matches!(
        session.eval_input("fn inc(x: Int) -> Int {\n  x + 1\n}"),
        ReplOutput::Value(_)
    ));
    assert!(matches!(
        session.eval_input(":type inc(41)"),
        ReplOutput::Info(_)
    ));
    assert!(matches!(
        session.eval_input(":effects inc(41)"),
        ReplOutput::Info(_)
    ));
    assert!(matches!(
        session.eval_input(":verify inc"),
        ReplOutput::Info(_)
    ));
    assert!(matches!(
        session.eval_input(":ast inc(41)"),
        ReplOutput::Info(_)
    ));
    assert!(matches!(
        session.eval_input(":ir inc(41)"),
        ReplOutput::Info(_)
    ));
    match session.eval_input(":rust0 inc(41)") {
        ReplOutput::Info(rs) => assert!(rs.contains("#![forbid(unsafe_code)]")),
        other => panic!("expected Rust-0 output from :rust0, got: {other:?}"),
    }

    // :save -> :reset -> :load roundtrip in temp_dir
    let tmp_path =
        std::env::temp_dir().join(format!("gift_repl_roundtrip_{}.gift", std::process::id()));
    let tmp_str = tmp_path.to_string_lossy().into_owned();
    assert!(matches!(
        session.eval_input(&format!(":save {tmp_str}")),
        ReplOutput::Info(_)
    ));

    assert!(matches!(session.eval_input(":reset"), ReplOutput::Info(_)));
    assert_eq!(session.decl_count(), 0);
    assert_eq!(session.fuel_budget(), 50_000);
    assert_eq!(session.rng_seed(), 0xCAFE);

    assert!(matches!(
        session.eval_input(&format!(":load {tmp_str}")),
        ReplOutput::Info(_)
    ));
    let _ = std::fs::remove_file(&tmp_path);
    assert_eq!(session.decl_count(), 1);

    // :quit
    assert_eq!(session.eval_input(":quit"), ReplOutput::Exit);
}

#[test]
fn piped_cursor_repl_io_transcript_executes_multiline_and_exits_cleanly() {
    let transcript = "\
fn add_two(x: Int) -> Int {
  x + 2
}
add_two(40)
:fuel 42000
:help
:quit
";
    let reader = Cursor::new(transcript.as_bytes());
    let mut out_buf: Vec<u8> = Vec::new();
    let opts = ReplOptions {
        batch: true,
        ..ReplOptions::default()
    };

    let code = run_repl_io(reader, &mut out_buf, opts);
    assert_eq!(code, ExitCode::SUCCESS);
    let rendered = String::from_utf8(out_buf).expect("UTF-8 REPL output");
    assert!(rendered.contains("defined Fn `add_two`"));
    assert!(rendered.contains("cell #2 ok"));
    assert!(rendered.contains("fuel budget set to 42000"));
    assert!(rendered.contains(":verify <unit>"));
}
