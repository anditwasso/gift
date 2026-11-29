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

    // Subsequent valid expression using `double_val` returns the real evaluated value 42.
    match session.eval_input("double_val(21)") {
        ReplOutput::Value(msg) => {
            assert!(msg.contains("=> 42"), "expected `=> 42`, got: {msg}");
            assert!(msg.contains("cell #2"));
        }
        other => panic!("expected Value after rollback, got: {other:?}"),
    }
    assert_eq!(session.cell_seq(), 2);
}

#[test]
fn session_defines_redefines_functions_and_evaluates_non_int_cells() {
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
        ReplOutput::Value(msg) => assert!(msg.contains("=> 15"), "expected `=> 15`, got: {msg}"),
        other => panic!("expected Value for redefined fn call, got: {other:?}"),
    }

    // Non-Int Bool and Text expressions evaluate cleanly with real values.
    match session.eval_input("10 > 3") {
        ReplOutput::Value(msg) => {
            assert!(msg.contains("=> true"), "expected `=> true`, got: {msg}");
        }
        other => panic!("expected Value for Bool comparison, got: {other:?}"),
    }

    match session.eval_input("\"hello\"") {
        ReplOutput::Value(msg) => {
            assert!(
                msg.contains("=> \"hello\""),
                "expected `=> \"hello\"`, got: {msg}"
            );
        }
        other => panic!("expected Value for Text literal, got: {other:?}"),
    }
}

#[test]
fn meta_commands_cover_all_13_commands_and_save_load_bindings_roundtrip() {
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

    // Define a function and a local binding, then test :type, :effects, :verify, :ast, :ir, :rust0
    assert!(matches!(
        session.eval_input("fn inc(x: Int) -> Int {\n  x + 1\n}"),
        ReplOutput::Value(_)
    ));
    match session.eval_input("bind base = 40") {
        ReplOutput::Value(msg) => {
            assert!(
                msg.contains("bound `base` = 40"),
                "expected bound value 40, got: {msg}"
            );
        }
        other => panic!("expected Value for bind base = 40, got: {other:?}"),
    }
    assert_eq!(session.binding_count(), 1);

    // Real :type output for Int, Bool, Text, and declared function signature.
    match session.eval_input(":type inc(41)") {
        ReplOutput::Info(info) => {
            assert!(
                info.contains("inc(41) : Int"),
                "expected `inc(41) : Int`, got: {info}"
            );
        }
        other => panic!("expected Info for :type inc(41), got: {other:?}"),
    }
    match session.eval_input(":type 1 < 2") {
        ReplOutput::Info(info) => {
            assert!(
                info.contains("1 < 2 : Bool"),
                "expected `1 < 2 : Bool`, got: {info}"
            );
        }
        other => panic!("expected Info for :type 1 < 2, got: {other:?}"),
    }
    match session.eval_input(":type \"gift\"") {
        ReplOutput::Info(info) => {
            assert!(
                info.contains("\"gift\" : Text"),
                "expected `\"gift\" : Text`, got: {info}"
            );
        }
        other => panic!("expected Info for :type string, got: {other:?}"),
    }
    match session.eval_input(":type inc") {
        ReplOutput::Info(info) => {
            assert!(
                info.contains("inc : fn(x: Int) -> Int"),
                "expected declared fn signature, got: {info}"
            );
        }
        other => panic!("expected Info for :type inc, got: {other:?}"),
    }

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

    // Real :ir output includes both MIR/M0-ANF summary and numbered VM bytecode instructions.
    match session.eval_input(":ir inc(41)") {
        ReplOutput::Info(ir_text) => {
            assert!(
                ir_text.contains("MIR/M0-ANF summary"),
                "missing MIR summary: {ir_text}"
            );
            assert!(
                ir_text.contains("P-1 VM bytecode"),
                "missing P-1 VM bytecode: {ir_text}"
            );
            assert!(
                ir_text.contains("0000:"),
                "missing numbered bytecode ops: {ir_text}"
            );
        }
        other => panic!("expected Info for :ir inc(41), got: {other:?}"),
    }

    match session.eval_input(":rust0 inc(41)") {
        ReplOutput::Info(rs) => assert!(rs.contains("#![forbid(unsafe_code)]")),
        other => panic!("expected Rust-0 output from :rust0, got: {other:?}"),
    }

    // :save -> :reset -> :load roundtrip preserves both declarations AND local bindings cleanly.
    let saved_preview = session.render_session_source();
    assert!(saved_preview.contains("bind base = 40"));
    assert!(!saved_preview.contains("fn repl_session_bindings"));

    let tmp_path =
        std::env::temp_dir().join(format!("gift_repl_roundtrip_{}.gift", std::process::id()));
    let tmp_str = tmp_path.to_string_lossy().into_owned();
    assert!(matches!(
        session.eval_input(&format!(":save {tmp_str}")),
        ReplOutput::Info(_)
    ));

    assert!(matches!(session.eval_input(":reset"), ReplOutput::Info(_)));
    assert_eq!(session.decl_count(), 0);
    assert_eq!(session.binding_count(), 0);
    assert_eq!(session.fuel_budget(), 50_000);
    assert_eq!(session.rng_seed(), 0xCAFE);

    assert!(matches!(
        session.eval_input(&format!(":load {tmp_str}")),
        ReplOutput::Info(_)
    ));
    let _ = std::fs::remove_file(&tmp_path);
    assert_eq!(session.decl_count(), 1);
    assert_eq!(session.binding_count(), 1);

    // Restored binding `base` and restored function `inc` evaluate together to 41.
    match session.eval_input("inc(base)") {
        ReplOutput::Value(msg) => assert!(msg.contains("=> 41"), "expected `=> 41`, got: {msg}"),
        other => panic!("expected Value after :load bindings roundtrip, got: {other:?}"),
    }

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
    assert!(rendered.contains("=> 42"));
    assert!(rendered.contains("fuel budget set to 42000"));
    assert!(rendered.contains(":verify <unit>"));
}
#[test]
fn annotated_local_binding_checks_the_declared_type_before_committing() {
    let mut session = ReplSession::new();
    let mismatch = session.eval_input("bind sample: Bool = 5");
    assert!(
        matches!(mismatch, ReplOutput::Diagnostics(_)),
        "the declared Bool should reject an Int binding: {mismatch:?}"
    );
    assert_eq!(session.binding_count(), 0);
    assert_eq!(session.cell_seq(), 0);

    let accepted = session.eval_input("bind sample: Int = 5");
    assert!(
        matches!(accepted, ReplOutput::Value(ref value) if value.contains("= 5")),
        "a matching declaration should evaluate and commit the actual value: {accepted:?}"
    );
    assert_eq!(session.binding_count(), 1);
}
