// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]

//! Standalone CLI entry point for the Gift Wall 2 verifier (`gift-verifier`).
//!
//! Verifies emitted Rust-0 `.rs` artifacts against static AST and stack-frame
//! bounds and optionally checks bound `GFC1 v2` proof certificates and source
//! or binary digests.


use gift_verifier::rust0_ast_verifier::{CORE_M0_MAX_STACK_BYTES, Rust0Config};
use gift_verifier::{Wall2Error, verify_wall2_bundle};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;


struct CliArgs {
    rust0_path: PathBuf,
    cert_path: Option<PathBuf>,
    gift_src_path: Option<PathBuf>,
    bin_path: Option<PathBuf>,
    strict: bool,
    max_stack: usize,
}


fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("error: {msg}");
            eprintln!(
                "usage: gift-verifier --rust0 <file.rs> [--cert <file.gfc1>] [--gift-src <file.gift>] [--bin <artifact>] [--strict] [--max-stack <bytes>]"
            );
            return ExitCode::from(2);
        }
    };


    let rust0_src = match fs::read_to_string(&args.rust0_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("E-W2-IO: failed to read rust0 file `{}`: {e}", args.rust0_path.display());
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


    let cfg = Rust0Config {
        max_stack_bytes: args.max_stack,
        forbid_heap_alloc: false,
    };


    match verify_wall2_bundle(
        &rust0_src,
        cfg,
        cert_bytes.as_deref(),
        gift_src.as_deref(),
        bin_bytes.as_deref(),
        args.strict,
    ) {
        Ok(report) => {
            println!(
                "WALL2 PASS: fns={} max_stack={}B/{}B cert_verified={} symbol={}",
                report.verified_functions,
                report.max_estimated_stack_bytes,
                args.max_stack,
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


fn read_opt_bytes(path: &Option<PathBuf>, label: &str) -> Result<Option<Vec<u8>>, ExitCode> {
    let Some(p) = path else {
        return Ok(None);
    };
    fs::read(p).map(Some).map_err(|e| {
        eprintln!("E-W2-IO: failed to read {label} file `{}`: {e}", p.display());
        ExitCode::from(12)
    })
}


fn parse_args() -> Result<CliArgs, String> {
    let mut iter = env::args().skip(1);
    let mut rust0_path: Option<PathBuf> = None;
    let mut cert_path: Option<PathBuf> = None;
    let mut gift_src_path: Option<PathBuf> = None;
    let mut bin_path: Option<PathBuf> = None;
    let mut strict = false;
    let mut max_stack = CORE_M0_MAX_STACK_BYTES;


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
            "--max-stack" => {
                let raw = iter.next().ok_or("--max-stack requires a byte count")?;
                max_stack = raw
                    .parse::<usize>()
                    .map_err(|_| format!("invalid --max-stack value: {raw}"))?;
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
        max_stack,
    })
}