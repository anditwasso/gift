// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

const BUF_CAP_4K: usize = 4_096;
use std::io::{BufReader, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::protocol::{
    HANDSHAKE_TOKEN, POP_SYNC_TOKEN, build_session_prelude, read_balanced_sexpr_bounded,
    validate_external_proof, validate_external_unsat_core,
};
use super::types::{NamedAssertion, SmtPoolError, SmtQueryResult, SmtWorkerConfig};

pub(super) struct BoundedStderr {
    pub(super) bytes: Vec<u8>,
    truncated: bool,
}

pub(super) struct SubprocessWorker {
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout_req_tx: mpsc::Sender<()>,
    stdout_resp_rx: mpsc::Receiver<Result<String, SmtPoolError>>,
    pub(super) stderr_state: Arc<Mutex<BoundedStderr>>,
    cfg: SmtWorkerConfig,
    queries_executed: u64,
    pub(super) reaped: bool,
    pub(super) last_exit_status: Option<ExitStatus>,
}

impl SubprocessWorker {
    pub(super) fn from_spawned_child(
        mut child: Child,
        binary: &str,
        cfg: &SmtWorkerConfig,
    ) -> Result<Self, SmtPoolError> {
        let Some(child_stdin) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: "failed to capture stdin".to_owned(),
            });
        };
        let Some(child_stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: "failed to capture stdout".to_owned(),
            });
        };
        let Some(mut child_stderr) = child.stderr.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: "failed to capture stderr".to_owned(),
            });
        };

        let stderr_state = Arc::new(Mutex::new(BoundedStderr {
            bytes: Vec::new(),
            truncated: false,
        }));
        let stderr_state_bg = Arc::clone(&stderr_state);
        let max_stderr_bytes = cfg.max_sexpr_bytes;
        thread::spawn(move || {
            let mut chunk = [0u8; BUF_CAP_4K];
            loop {
                match child_stderr.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if let Ok(mut guard) = stderr_state_bg.lock() {
                            if guard.bytes.len() < max_stderr_bytes {
                                let remaining = max_stderr_bytes - guard.bytes.len();
                                let take = n.min(remaining);
                                if let Some(slice) = chunk.get(..take) {
                                    guard.bytes.extend_from_slice(slice);
                                }
                                if n > take {
                                    guard.truncated = true;
                                }
                            } else {
                                guard.truncated = true;
                            }
                        }
                    }
                }
            }
        });

        let (stdout_req_tx, stdout_req_rx) = mpsc::channel::<()>();
        let (stdout_resp_tx, stdout_resp_rx) = mpsc::channel::<Result<String, SmtPoolError>>();
        let max_sexpr_bytes = cfg.max_sexpr_bytes;
        let max_sexpr_depth = cfg.max_sexpr_depth;
        thread::spawn(move || {
            let mut reader = BufReader::new(child_stdout);
            while stdout_req_rx.recv().is_ok() {
                let res =
                    read_balanced_sexpr_bounded(&mut reader, max_sexpr_bytes, max_sexpr_depth);
                let is_err = res.is_err();
                if stdout_resp_tx.send(res).is_err() || is_err {
                    break;
                }
            }
        });

        Ok(Self {
            child,
            stdin: BufWriter::new(child_stdin),
            stdout_req_tx,
            stdout_resp_rx,
            stderr_state,
            cfg: cfg.clone(),
            queries_executed: 0,
            reaped: false,
            last_exit_status: None,
        })
    }

    pub(super) fn spawn(cfg: &SmtWorkerConfig) -> Result<Self, SmtPoolError> {
        let binary = cfg.resolved_binary();
        let args = cfg.solver.default_args(cfg);
        let child = Command::new(binary)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| SmtPoolError::SpawnFailed {
                binary: binary.to_owned(),
                detail: e.to_string(),
            })?;

        let mut worker = Self::from_spawned_child(child, binary, cfg)?;
        let deadline = Instant::now() + Duration::from_millis(cfg.timeout_ms);

        let prelude = build_session_prelude(cfg);
        worker.write_line(&prelude)?;
        worker.write_line(&format!("(echo \"{HANDSHAKE_TOKEN}\")"))?;
        worker.flush()?;

        let ack = worker.read_response_with_deadline(deadline)?;
        let cleaned = ack.trim_matches('\u{22}');
        if cleaned != HANDSHAKE_TOKEN {
            worker.terminate_and_reap();
            return Err(SmtPoolError::ProtocolError(format!(
                "unexpected handshake response: {ack}"
            )));
        }

        Ok(worker)
    }

    fn read_stderr_snippet(&self) -> String {
        let Ok(guard) = self.stderr_state.lock() else {
            return String::new();
        };
        if guard.bytes.is_empty() {
            return String::new();
        }
        let text = String::from_utf8_lossy(&guard.bytes);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if guard.truncated {
            format!(
                "; stderr (truncated to {} bytes): {trimmed}",
                self.cfg.max_sexpr_bytes
            )
        } else {
            format!("; stderr: {trimmed}")
        }
    }

    /// Immediately terminates (if still running) and reaps the child process (`kill` + `wait`) to prevent zombie leaks.
    fn terminate_and_reap(&mut self) -> Option<ExitStatus> {
        if self.reaped {
            return self.last_exit_status;
        }
        match self.child.try_wait() {
            Ok(Some(status)) => {
                self.last_exit_status = Some(status);
                self.reaped = true;
                Some(status)
            }
            Ok(None) | Err(_) => {
                let _ = self.child.kill();
                let status = self.child.wait().ok();
                self.last_exit_status = status;
                self.reaped = true;
                status
            }
        }
    }

    pub(super) fn read_response_with_deadline(
        &mut self,
        deadline: Instant,
    ) -> Result<String, SmtPoolError> {
        if self.cfg.timeout_ms == 0 {
            self.terminate_and_reap();
            return Err(SmtPoolError::Timeout {
                timeout_ms: 0,
                detail: "timeout_ms=0 deterministic cutoff".to_owned(),
            });
        }
        let now = Instant::now();
        if now >= deadline {
            self.terminate_and_reap();
            let stderr = self.read_stderr_snippet();
            return Err(SmtPoolError::Timeout {
                timeout_ms: self.cfg.timeout_ms,
                detail: format!(
                    "SMT solver exceeded deadline ({}ms) and was killed/reaped{stderr}",
                    self.cfg.timeout_ms
                ),
            });
        }
        let remaining = deadline.saturating_duration_since(now);
        if self.stdout_req_tx.send(()).is_err() {
            let status = self.terminate_and_reap();
            let stderr = self.read_stderr_snippet();
            return Err(SmtPoolError::IoFailure(format!(
                "SMT stdout reader disconnected (status={status:?}){stderr}"
            )));
        }
        match self.stdout_resp_rx.recv_timeout(remaining) {
            Ok(Ok(sexpr)) => Ok(sexpr),
            Ok(Err(err)) => {
                let status = self.terminate_and_reap();
                let stderr = self.read_stderr_snippet();
                if stderr.is_empty() && status.is_none() {
                    Err(err)
                } else {
                    Err(SmtPoolError::ProtocolError(format!(
                        "{err} (status={status:?}){stderr}"
                    )))
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                self.terminate_and_reap();
                let stderr = self.read_stderr_snippet();
                Err(SmtPoolError::Timeout {
                    timeout_ms: self.cfg.timeout_ms,
                    detail: format!(
                        "SMT solver timed out after {}ms and was killed/reaped{stderr}",
                        self.cfg.timeout_ms
                    ),
                })
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let status = self.terminate_and_reap();
                let stderr = self.read_stderr_snippet();
                Err(SmtPoolError::IoFailure(format!(
                    "SMT solver exited unexpectedly (status={status:?}){stderr}"
                )))
            }
        }
    }

    #[inline]
    fn write_line(&mut self, s: &str) -> Result<(), SmtPoolError> {
        if let Err(e) = writeln!(self.stdin, "{s}") {
            let status = self.terminate_and_reap();
            let stderr = self.read_stderr_snippet();
            return Err(SmtPoolError::IoFailure(format!(
                "{e} (status={status:?}){stderr}"
            )));
        }
        Ok(())
    }

    #[inline]
    fn flush(&mut self) -> Result<(), SmtPoolError> {
        if let Err(e) = self.stdin.flush() {
            let status = self.terminate_and_reap();
            let stderr = self.read_stderr_snippet();
            return Err(SmtPoolError::IoFailure(format!(
                "{e} (status={status:?}){stderr}"
            )));
        }
        Ok(())
    }

    pub(super) fn execute_scoped(
        &mut self,
        declarations: &[String],
        assertions: &[NamedAssertion],
    ) -> Result<SmtQueryResult, SmtPoolError> {
        let deadline = Instant::now() + Duration::from_millis(self.cfg.timeout_ms);
        self.write_line("(push 1)")?;
        for decl in declarations {
            let trimmed = decl.trim();
            if !trimmed.is_empty() {
                self.write_line(trimmed)?;
            }
        }
        for assertion in assertions {
            self.write_line(&format!(
                "(assert (! {} :named {}))",
                assertion.expr, assertion.label
            ))?;
        }
        self.write_line("(check-sat)")?;
        self.flush()?;

        let status = self.read_response_with_deadline(deadline)?;
        let result = match status.as_str() {
            "sat" => SmtQueryResult::Sat,
            "unsat" => {
                let unsat_core = if self.cfg.produce_unsat_cores {
                    self.write_line("(get-unsat-core)")?;
                    self.flush()?;
                    let raw_core = self.read_response_with_deadline(deadline)?;
                    match validate_external_unsat_core(&raw_core, !assertions.is_empty()) {
                        Ok(core) => core,
                        Err(err) => {
                            self.terminate_and_reap();
                            return Err(err);
                        }
                    }
                } else {
                    Vec::new()
                };

                let alethe_proof = if self.cfg.produce_proofs {
                    self.write_line("(get-proof)")?;
                    self.flush()?;
                    let raw_proof = self.read_response_with_deadline(deadline)?;
                    match validate_external_proof(&raw_proof) {
                        Ok(proof) => Some(proof),
                        Err(err) => {
                            self.terminate_and_reap();
                            return Err(err);
                        }
                    }
                } else {
                    None
                };

                SmtQueryResult::Unsat {
                    unsat_core,
                    alethe_proof,
                }
            }
            "unknown" => SmtQueryResult::Unknown("solver returned unknown".to_owned()),
            "timeout" => {
                self.terminate_and_reap();
                return Err(SmtPoolError::Timeout {
                    timeout_ms: self.cfg.timeout_ms,
                    detail: "SMT solver reported timeout on check-sat".to_owned(),
                });
            }
            other if other.starts_with("(error") => {
                self.terminate_and_reap();
                return Err(SmtPoolError::ProtocolError(format!(
                    "solver returned error on check-sat: {other}"
                )));
            }
            other => SmtQueryResult::Unknown(format!("unexpected check-sat output: {other}")),
        };

        self.write_line("(pop 1)")?;
        self.write_line(&format!("(echo \"{POP_SYNC_TOKEN}\")"))?;
        self.flush()?;
        let sync = self.read_response_with_deadline(deadline)?;
        if sync.trim_matches('\u{22}') != POP_SYNC_TOKEN {
            self.terminate_and_reap();
            return Err(SmtPoolError::ProtocolError(format!(
                "expected pop sync token `{POP_SYNC_TOKEN}`, got `{sync}`"
            )));
        }

        self.queries_executed = self.queries_executed.saturating_add(1);
        Ok(result)
    }
}

impl Drop for SubprocessWorker {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = writeln!(self.stdin, "(exit)");
            let _ = self.stdin.flush();
            let _ = self.terminate_and_reap();
        }
    }
}
