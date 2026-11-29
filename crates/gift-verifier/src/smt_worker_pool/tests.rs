// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::Cursor;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::sync::Mutex;
#[cfg(unix)]
use std::time::{Duration, Instant};

use super::protocol::{
    read_balanced_sexpr, read_balanced_sexpr_bounded, read_bounded_stream, validate_external_proof,
    validate_external_unsat_core,
};
#[cfg(unix)]
use super::subprocess::SubprocessWorker;
use super::*;

#[test]
fn config_validation_and_solver_args_are_deterministic() {
    assert!(!SmtWorkerConfig::default().allow_in_memory_fallback);

    let z3_cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3);
    let z3_args = SmtSolverKind::Z3.default_args(&z3_cfg);
    assert!(z3_args.iter().any(|a| a == "proof=true"));

    let cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Cvc5)
        .with_timeout_ms(2_500)
        .with_memory_limit_mb(256)
        .with_pool_size(2);
    assert!(cfg.validate().is_ok());

    let args = SmtSolverKind::Cvc5.default_args(&cfg);
    assert!(args.iter().any(|a| a == "--proof-format=alethe"));
    assert!(args.iter().any(|a| a == "--tlimit-per=2500"));
    assert!(args.iter().any(|a| a == "--seed=0"));

    let bad_pool = SmtWorkerConfig::default().with_pool_size(0);
    assert!(matches!(
        bad_pool.validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));

    let bad_mem = SmtWorkerConfig::default().with_memory_limit_mb(8);
    assert!(matches!(
        bad_mem.validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));
}

#[test]
fn default_config_fails_closed_when_external_binary_is_missing() {
    let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3);
    cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());
    assert!(matches!(
        SmtWorkerPool::new(cfg),
        Err(SmtPoolError::SpawnFailed { .. })
    ));
}

#[test]
fn read_balanced_sexpr_enforces_depth_limit_and_validates_external_responses() {
    let deep = format!(
        "{}x{}\n",
        "(".repeat((MAX_SMT_SEXPR_DEPTH as usize) + 2),
        ")".repeat((MAX_SMT_SEXPR_DEPTH as usize) + 2)
    );
    let mut cur = Cursor::new(deep.into_bytes());
    assert!(matches!(
        read_balanced_sexpr(&mut cur),
        Err(SmtPoolError::ProtocolError(_))
    ));

    assert!(matches!(
        validate_external_unsat_core("()", true),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        validate_external_unsat_core("(error \"disabled\")", true),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert_eq!(
        validate_external_unsat_core("(a1 a2)", true),
        Ok(vec!["a1".to_owned(), "a2".to_owned()])
    );

    assert!(matches!(
        validate_external_proof("()"),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        validate_external_proof("(error \"no proof\")"),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(validate_external_proof("(step t1 (cl) :rule resolution)").is_ok());
}

#[test]
fn rejects_unbalanced_or_injected_smt_inputs() {
    let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
        panic!("in-memory pool creation must succeed");
    };

    assert!(matches!(
        pool.check_sat_scoped(&["(exit)".to_owned()], &[]),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        pool.check_sat_scoped(&["(echo \"GIFT_POP_OK\")".to_owned()], &[]),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        pool.check_sat_scoped(&["(declare-const x Int".to_owned()], &[]),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        pool.check_sat_scoped(&[], &[NamedAssertion::new("bad label", "true")]),
        Err(SmtPoolError::ProtocolError(_))
    ));
    assert!(matches!(
        pool.check_sat_scoped(
            &[],
            &[NamedAssertion::new(
                "a1",
                "true) :named x)) (exit) (assert (! true"
            )]
        ),
        Err(SmtPoolError::ProtocolError(_))
    ));
}

#[test]
fn worker_slot_is_preserved_when_lazy_respawn_fails() {
    let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3).with_pool_size(1);
    cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());
    let mut workers = BTreeMap::new();
    workers.insert(0usize, None);
    let pool = SmtWorkerPool {
        config: cfg,
        workers: Mutex::new(workers),
        using_fallback: false,
    };

    assert!(matches!(
        pool.check_sat_scoped(&[], &[NamedAssertion::new("a1", "true")]),
        Err(SmtPoolError::SpawnFailed { .. })
    ));
    // Slot 0 must remain present (not permanently lost) on subsequent attempts.
    assert!(matches!(
        pool.check_sat_scoped(&[], &[NamedAssertion::new("a1", "true")]),
        Err(SmtPoolError::SpawnFailed { .. })
    ));
}

#[test]
fn scoped_protocol_commands_wrap_push_check_and_pop() {
    let cfg = SmtWorkerConfig::default();
    let decls = vec!["(declare-const x Int)".to_owned()];
    let asserts = vec![NamedAssertion::new("c1", "(>= x 10)")];
    let cmds = build_scoped_query_commands(&decls, &asserts, &cfg);

    assert_eq!(cmds.first().map(String::as_str), Some("(push 1)"));
    assert!(cmds.iter().any(|c| c == "(check-sat)"));
    assert!(cmds.iter().any(|c| c == "(get-unsat-core)"));
    assert!(cmds.iter().any(|c| c == "(get-proof)"));
    assert_eq!(cmds.last().map(String::as_str), Some("(pop 1)"));
}

#[test]
fn fallback_pool_handles_missing_binary_deterministically() {
    let mut cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3).with_in_memory_fallback(true);
    cfg.binary_path = Some("gift_nonexistent_smt_solver_bin_9999".to_owned());

    let Ok(pool) = SmtWorkerPool::new(cfg) else {
        panic!("expected fallback pool creation to succeed");
    };
    assert!(pool.is_using_fallback());

    let decls = vec!["(declare-const balance Int)".to_owned()];
    let sat_assertions = vec![
        NamedAssertion::new("a1", "(>= balance 0)"),
        NamedAssertion::new("a2", "(<= balance 100)"),
    ];
    assert_eq!(
        pool.check_sat_scoped(&decls, &sat_assertions),
        Ok(SmtQueryResult::Sat)
    );

    let unsat_assertions = vec![
        NamedAssertion::new("a1", "(>= balance 50)"),
        NamedAssertion::new("a2", "(<= balance 10)"),
        NamedAssertion::new("a3", "p_irrelevant"),
    ];
    let Ok(res) = pool.check_sat_scoped(&decls, &unsat_assertions) else {
        panic!("expected unsat result");
    };
    match res {
        SmtQueryResult::Unsat {
            unsat_core,
            alethe_proof,
        } => {
            assert_eq!(unsat_core, vec!["a1".to_owned(), "a2".to_owned()]);
            assert!(alethe_proof.is_some());
        }
        other => panic!("expected Unsat, got {other:?}"),
    }
}

#[test]
fn marco_extracts_exact_mus_and_enumerates_multiple_muses() {
    let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
        panic!("in-memory pool creation must succeed");
    };
    let decls = vec![
        "(declare-const x Int)".to_owned(),
        "(declare-const y Int)".to_owned(),
    ];
    let assertions = vec![
        NamedAssertion::new("c_x_lo", "(>= x 10)"),
        NamedAssertion::new("c_x_hi", "(<= x 5)"),
        NamedAssertion::new("c_noise", "(>= y 0)"),
        NamedAssertion::new("c_p_pos", "flag_ok"),
        NamedAssertion::new("c_p_neg", "(not flag_ok)"),
    ];

    let Ok(single) = pool.extract_mus_marco(&decls, &assertions) else {
        panic!("single MUS extraction failed");
    };
    assert_eq!(single.mus_labels.len(), 2);
    assert!(single.alethe_proof.is_some());

    let Ok(all) = pool.extract_all_muses_marco(&decls, &assertions, 4) else {
        panic!("MARCO MUS enumeration failed");
    };
    assert_eq!(all.muses.len(), 2);
    assert!(
        all.muses
            .contains(&vec!["c_x_lo".to_owned(), "c_x_hi".to_owned()])
    );
    assert!(
        all.muses
            .contains(&vec!["c_p_pos".to_owned(), "c_p_neg".to_owned()])
    );
}

#[test]
fn zero_timeout_returns_unknown_and_parse_unsat_core_works() {
    let cfg = SmtWorkerConfig::default().with_timeout_ms(0);
    let Ok(pool) = SmtWorkerPool::new_in_memory(cfg) else {
        panic!("in-memory pool creation must succeed");
    };
    let res = pool.check_sat_scoped(&[], &[NamedAssertion::new("c1", "false")]);
    assert!(matches!(res, Ok(SmtQueryResult::Unknown(_))));

    let parsed = parse_unsat_core_response(" ( c1   c2 c3 ) ");
    assert_eq!(
        parsed,
        vec!["c1".to_owned(), "c2".to_owned(), "c3".to_owned()]
    );
}

#[test]
fn rt07_config_injection_and_bounded_stdout_stderr_oom_defense() {
    let cfg = SmtWorkerConfig::for_solver(SmtSolverKind::Z3)
        .with_pool_size(4)
        .with_timeout_ms(1_250)
        .with_memory_limit_mb(128)
        .with_max_sexpr_bytes(64)
        .with_max_sexpr_depth(8);
    assert!(cfg.validate().is_ok());
    assert_eq!(cfg.pool_size, 4);
    assert_eq!(cfg.timeout_ms, 1_250);
    assert_eq!(cfg.memory_limit_mb, 128);
    assert_eq!(cfg.max_sexpr_bytes, 64);
    assert_eq!(cfg.max_sexpr_depth, 8);

    assert!(matches!(
        SmtWorkerConfig::default()
            .with_max_sexpr_bytes(0)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));
    assert!(matches!(
        SmtWorkerConfig::default()
            .with_max_sexpr_depth(0)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));
    assert!(matches!(
        SmtWorkerConfig::default()
            .with_max_sexpr_depth(-1)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));

    // OOM bomb defense on stdout S-expression reader with custom max_sexpr_bytes.
    let oversized_stdout = format!("({})\n", "a ".repeat(128));
    let mut cur_out = Cursor::new(oversized_stdout.into_bytes());
    assert!(matches!(
        read_balanced_sexpr_bounded(&mut cur_out, 32, 8),
        Err(SmtPoolError::ProtocolError(_))
    ));

    // Custom max_sexpr_depth enforced on stdout S-expression reader.
    let deep_stdout = "((((((((x))))))))\n";
    let mut cur_deep = Cursor::new(deep_stdout.as_bytes().to_vec());
    assert!(matches!(
        read_balanced_sexpr_bounded(&mut cur_deep, 1024, 4),
        Err(SmtPoolError::ProtocolError(_))
    ));
    let mut cur_ok = Cursor::new("((((x))))\n".as_bytes().to_vec());
    assert_eq!(
        read_balanced_sexpr_bounded(&mut cur_ok, 1024, 4),
        Ok("((((x))))".to_owned())
    );

    // OOM bomb defense on stderr stream reader: strictly caps captured bytes and drains remainder.
    let oversized_stderr = vec![b'E'; 10_000];
    let mut cur_err = Cursor::new(oversized_stderr);
    let Ok((captured, truncated)) = read_bounded_stream(&mut cur_err, 64) else {
        panic!("bounded stderr read must succeed without OOM");
    };
    assert_eq!(captured.len(), 64);
    assert!(truncated);

    // Custom max_sexpr_depth enforced on pool input validation.
    let tight_cfg = SmtWorkerConfig::default().with_max_sexpr_depth(3);
    let Ok(pool) = SmtWorkerPool::new_in_memory(tight_cfg) else {
        panic!("in-memory pool creation must succeed");
    };
    assert!(matches!(
        pool.check_sat_scoped(&[], &[NamedAssertion::new("d1", "((((x))))")]),
        Err(SmtPoolError::ProtocolError(_))
    ));
}

#[cfg(unix)]
#[test]
fn rt07_subprocess_timeout_and_abnormal_exit_kill_and_reap_without_zombie() {
    if !std::path::Path::new("/bin/sh").exists() {
        return;
    }
    // 1. Timeout path: child hangs on sleep -> must immediately kill + wait (reaped == true).
    let timeout_cfg = SmtWorkerConfig::default()
        .with_timeout_ms(80)
        .with_max_sexpr_bytes(128);
    let child = Command::new("/bin/sh")
        .args(["-c", "sleep 5"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn /bin/sh sleep");
    let mut worker = SubprocessWorker::from_spawned_child(child, "/bin/sh", &timeout_cfg)
        .expect("wrap spawned child");
    let start = Instant::now();
    let res = worker.read_response_with_deadline(start + Duration::from_millis(80));
    assert!(matches!(
        res,
        Err(SmtPoolError::Timeout { timeout_ms: 80, .. })
    ));
    assert!(worker.reaped, "timed-out worker must be killed and reaped");
    assert!(
        worker.last_exit_status.is_some(),
        "reaped worker must record exit status"
    );
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "timeout must kill child promptly rather than waiting for sleep"
    );

    // 2. Abnormal exit + bounded stderr OOM defense: child emits 8 KiB to stderr and exits 1.
    let stderr_cfg = SmtWorkerConfig::default()
        .with_timeout_ms(1_000)
        .with_max_sexpr_bytes(64);
    let crash_child = Command::new("/bin/sh")
        .args(["-c", "head -c 8192 /dev/zero | tr '\\0' 'X' >&2; exit 1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn crashing /bin/sh");
    let mut crash_worker =
        SubprocessWorker::from_spawned_child(crash_child, "/bin/sh", &stderr_cfg)
            .expect("wrap crashing child");
    let crash_res =
        crash_worker.read_response_with_deadline(Instant::now() + Duration::from_millis(1_000));
    assert!(crash_res.is_err());
    assert!(crash_worker.reaped, "crashed worker must be reaped");
    let stderr_guard = crash_worker.stderr_state.lock().expect("stderr lock");
    assert!(
        stderr_guard.bytes.len() <= 64,
        "captured stderr must never exceed max_sexpr_bytes"
    );
}

#[test]
fn bounded_pool_rejects_unbounded_config_empty_step_proofs_and_timeout_alethe_import() {
    // Upper-bound config caps fail closed.
    assert!(matches!(
        SmtWorkerConfig::default()
            .with_pool_size(MAX_SMT_POOL_SIZE + 1)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));
    assert!(matches!(
        SmtWorkerConfig::default()
            .with_max_sexpr_bytes(MAX_SMT_SEXPR_BYTES + 1)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));
    assert!(matches!(
        SmtWorkerConfig::default()
            .with_max_sexpr_depth(MAX_SMT_SEXPR_DEPTH + 1)
            .validate(),
        Err(SmtPoolError::InvalidConfig(_))
    ));

    // Empty-step proof wrappers, non-list atoms, error S-expressions, NUL bytes, and unbalanced parens fail closed.
    for bad_proof in [
        "",
        "   ",
        "()",
        "(   )",
        "(proof)",
        "(proof   )",
        "(unsat)",
        "timeout",
        "unknown",
        "( error \"disabled\")",
        "(step t1 (cl) :rule resolution",
        "(step t1 (cl)\0 :rule resolution)",
    ] {
        assert!(
            matches!(
                validate_external_proof(bad_proof),
                Err(SmtPoolError::ProtocolError(_))
            ),
            "expected protocol rejection for forged/empty proof `{bad_proof:?}`"
        );
    }

    // Timeout (timeout_ms = 0) fails closed as SmtPoolError::Timeout on verified Alethe import.
    let timeout_cfg = SmtWorkerConfig::default().with_timeout_ms(0);
    let Ok(timeout_pool) = SmtWorkerPool::new_in_memory(timeout_cfg) else {
        panic!("in-memory pool creation must succeed");
    };
    assert!(matches!(
        timeout_pool.check_sat_and_verify_alethe(&[], &[NamedAssertion::new("c1", "false")], true),
        Err(SmtPoolError::Timeout { timeout_ms: 0, .. })
    ));

    // Missing proof (produce_proofs = false) fails closed on verified Alethe import.
    let mut no_proof_cfg = SmtWorkerConfig::default();
    no_proof_cfg.produce_proofs = false;
    let Ok(no_proof_pool) = SmtWorkerPool::new_in_memory(no_proof_cfg) else {
        panic!("in-memory pool creation must succeed");
    };
    assert!(matches!(
        no_proof_pool.check_sat_and_verify_alethe(&[], &[NamedAssertion::new("c1", "false")], true),
        Err(SmtPoolError::ProtocolError(_))
    ));

    // Ungrounded label-only stub synthesized by in-memory worker is rejected fail-closed by Alethe verifier.
    let Ok(pool) = SmtWorkerPool::new_in_memory(SmtWorkerConfig::default()) else {
        panic!("in-memory pool creation must succeed");
    };
    let decls = vec!["(declare-const x Int)".to_owned()];
    let unsat_asserts = vec![
        NamedAssertion::new("h_lo", "(>= x 10)"),
        NamedAssertion::new("h_hi", "(<= x 5)"),
    ];
    assert!(matches!(
        pool.check_sat_and_verify_alethe(&decls, &unsat_asserts, true),
        Err(SmtPoolError::ProtocolError(_))
    ));
}
