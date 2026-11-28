// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]

//! Standalone CLI entry point for the Gift Wall 2 verifier (`gift-verifier`).
//!
//! Verifies emitted Rust-0 `.rs` artifacts against static AST and target-derived
//! stack-frame bounds and optionally checks bound `GFC1 v2` proof certificates
//! and source or binary digests.

use gift_verifier::rust0_ast_verifier::{Rust0Config, TargetStackPolicy};
use gift_verifier::{Wall2Error, verify_wall2_bundle_with_receipt};
use std::env;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

const MAX_INPUT_FILE_BYTES: u64 = 16 * 1024 * 1024;

struct CliArgs {
    rust0_path: PathBuf,
    cert_path: Option<PathBuf>,
    gift_src_path: Option<PathBuf>,
    bin_path: Option<PathBuf>,
    strict: bool,
    forbid_heap_alloc: bool,
    stack_policy: TargetStackPolicy,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("error: {msg}");
            eprintln!(
                "usage: gift-verifier --rust0 <file.rs> [--cert <file.gfc1>] [--gift-src <file.gift>] [--bin <artifact>] [--strict] [--forbid-heap-alloc] [--thread-stack-bytes <bytes>] [--max-stack-bytes <bytes>]"
            );
            return ExitCode::from(2);
        }
    };

    let rust0_bytes = match read_bounded_bytes(&args.rust0_path, "rust0") {
        Ok(b) => b,
        Err(code) => return code,
    };
    let rust0_src = match String::from_utf8(rust0_bytes) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "E-W2-IO: rust0 file `{}` is not valid UTF-8: {e}",
                args.rust0_path.display()
            );
            return ExitCode::from(12);
        }
    };

    let cert_bytes = match read_opt_bytes(&args.cert_path, "cert") {
        Ok(v) => v,
        Err(code) => return code,
    };
    let gift_src = match read_opt_bytes(&args.gift_src_path, "gift-src") {
        Ok(v) => v,
        Err(code) => return code,
    };
    let bin_bytes = match read_opt_bytes(&args.bin_path, "bin") {
        Ok(v) => v,
        Err(code) => return code,
    };

    let cfg = Rust0Config::with_stack_policy(args.stack_policy, args.forbid_heap_alloc);

    match verify_wall2_bundle_with_receipt(
        &rust0_src,
        cfg,
        cert_bytes.as_deref(),
        gift_src.as_deref(),
        bin_bytes.as_deref(),
        args.strict,
    ) {
        Ok((report, receipt)) => {
            println!(
                "WALL2 PASS: fns={} max_stack={}B/{}B cert_verified={} symbol={}",
                report.verified_functions,
                report.max_estimated_stack_bytes,
                receipt.effective_max_stack_bytes(),
                report.cert_verified,
                report.fn_symbol.as_deref().unwrap_or("-")
            );
            ExitCode::SUCCESS
        }
        Err(Wall2Error::Ast(violations)) => {
            for v in &violations {
                eprintln!("[{}] ({}) {}", v.code, v.context, v.detail);
            }
            eprintln!("WALL2 REJECT: {} Rust-0 AST violation(s)", violations.len());
            ExitCode::from(10)
        }
        Err(Wall2Error::Cert(err)) => {
            eprintln!("[E-W2-CERT] GFC1 v2 verification failed: {err:?}");
            ExitCode::from(11)
        }
    }
}

fn read_bounded_bytes(path: &PathBuf, label: &str) -> Result<Vec<u8>, ExitCode> {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "E-W2-IO: failed to open {label} file `{}`: {e}",
                path.display()
            );
            return Err(ExitCode::from(12));
        }
    };
    let mut limited = file.take(MAX_INPUT_FILE_BYTES);
    let mut buf = Vec::new();
    if let Err(e) = limited.read_to_end(&mut buf) {
        eprintln!(
            "E-W2-IO: failed to read {label} file `{}`: {e}",
            path.display()
        );
        return Err(ExitCode::from(12));
    }
    let mut probe = [0u8; 1];
    match limited.into_inner().read(&mut probe) {
        Ok(0) => Ok(buf),
        Ok(_) => {
            eprintln!(
                "E-W2-IO: {label} file `{}` exceeds {} byte limit",
                path.display(),
                MAX_INPUT_FILE_BYTES
            );
            Err(ExitCode::from(12))
        }
        Err(e) => {
            eprintln!(
                "E-W2-IO: failed to verify EOF on {label} file `{}`: {e}",
                path.display()
            );
            Err(ExitCode::from(12))
        }
    }
}

fn read_opt_bytes(path: &Option<PathBuf>, label: &str) -> Result<Option<Vec<u8>>, ExitCode> {
    let Some(p) = path else {
        return Ok(None);
    };
    read_bounded_bytes(p, label).map(Some)
}

fn parse_args() -> Result<CliArgs, String> {
    let mut iter = env::args().skip(1);
    let mut rust0_path: Option<PathBuf> = None;
    let mut cert_path: Option<PathBuf> = None;
    let mut gift_src_path: Option<PathBuf> = None;
    let mut bin_path: Option<PathBuf> = None;
    let mut strict = false;
    let mut forbid_heap_alloc = false;
    let mut stack_policy = TargetStackPolicy::embedded_core_m0();

    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--rust0" => {
                rust0_path = Some(PathBuf::from(
                    iter.next().ok_or("--rust0 requires a file path")?,
                ));
            }
            "--cert" => {
                cert_path = Some(PathBuf::from(
                    iter.next().ok_or("--cert requires a file path")?,
                ));
            }
            "--gift-src" => {
                gift_src_path = Some(PathBuf::from(
                    iter.next().ok_or("--gift-src requires a file path")?,
                ));
            }
            "--bin" => {
                bin_path = Some(PathBuf::from(
                    iter.next().ok_or("--bin requires a file path")?,
                ));
            }
            "--strict" => strict = true,
            "--forbid-heap-alloc" => forbid_heap_alloc = true,
            "--thread-stack-bytes" => {
                let raw = iter
                    .next()
                    .ok_or("--thread-stack-bytes requires a byte count")?;
                stack_policy.target_thread_stack_bytes = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --thread-stack-bytes value: {raw}"))?;
            }
            "--max-stack-bytes" | "--max-stack" => {
                let raw = iter
                    .next()
                    .ok_or("--max-stack-bytes requires a byte count")?;
                let parsed = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid {flag} value: {raw}"))?;
                stack_policy.configured_max_step_stack_bytes = Some(parsed);
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    let rust0_path = rust0_path.ok_or("missing required --rust0 <file.rs>")?;
    Ok(CliArgs {
        rust0_path,
        cert_path,
        gift_src_path,
        bin_path,
        strict,
        forbid_heap_alloc,
        stack_policy,
    })
}
