//! Host transport only: bounded stdin (or bounded `--diff-gift`, `--compile-workspace`, `--diff-workspace` paths) -> pure compiler -> stdout.
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use gift_author_kernel::{MAX_SOURCE_BYTES, binding, compile, reader, model::fail};

const VERSION_BANNER: &str = "gift-author-kernel 0.1.0 (Gift v1.0 Stage 7-15 Multi-Crate)";

const HELP_USAGE: &str = "\
gift-author-kernel 0.1.0 (Gift v1.0 Stage 7-15 Multi-Crate)

USAGE:
    gift-author-kernel [FLAG]

FLAGS:
    (no args)                               Compile source from stdin
    --read                                  Parse and output AST JSON from stdin
    --names                                 Run binding analysis from stdin
    --analyze                               Analyze project request JSON from stdin
    --generate                              Generate project artifacts from stdin
    --emit-m0                               Emit M0 module JSON from stdin
    --emit-m0-rust-only                     Emit Rust-only M0 module JSON from stdin
    --compile-gift                          Compile Gift request JSON from stdin
    --diff-gift <old.gift> <new.gift>       Diff two Gift source files
    --compile-workspace <dir>               Compile a Gift workspace directory
    --diff-workspace <old_dir> <new_dir>    Diff two Gift workspace directories
    --verify-report <report.json>           Independently verify a compile report
    --lsp-diagnostics <file.gift>           Emit LSP diagnostics notification JSON
    -V, --version                           Print version information and exit
    -h, --help                              Print this help message and exit";

fn read_bounded_file(path: &Path) -> Result<Vec<u8>, gift_author_kernel::model::Diagnostic> {
    let file = File::open(path)
        .map_err(|error| fail("InputFailure", "", format!("{}: {error}", path.display())))?;
    let mut bytes = Vec::new();
    file.take((MAX_SOURCE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| fail("InputFailure", "", format!("{}: {error}", path.display())))?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(fail("ResourceLimit", "", format!("{}: input exceeds the compiler budget", path.display())));
    }
    Ok(bytes)
}

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.len() == 1 && (arguments[0] == "--version" || arguments[0] == "-V") {
        let mut stdout = io::stdout().lock();
        if writeln!(stdout, "{VERSION_BANNER}").is_err() {
            std::process::exit(2);
        }
        std::process::exit(0);
    }
    if arguments.len() == 1 && (arguments[0] == "--help" || arguments[0] == "-h") {
        let mut stdout = io::stdout().lock();
        if writeln!(stdout, "{HELP_USAGE}").is_err() {
            std::process::exit(2);
        }
        std::process::exit(0);
    }

    let read_only = arguments.len() == 1 && arguments[0] == "--read";
    let names_only = arguments.len() == 1 && arguments[0] == "--names";
    let analyze = arguments.len() == 1 && arguments[0] == "--analyze";
    let generate = arguments.len() == 1 && arguments[0] == "--generate";
    let emit_m0 = arguments.len() == 1 && arguments[0] == "--emit-m0";
    let emit_m0_rust_only = arguments.len() == 1 && arguments[0] == "--emit-m0-rust-only";
    let compile_gift = arguments.len() == 1 && arguments[0] == "--compile-gift";
    let diff_gift = arguments.len() == 3 && arguments[0] == "--diff-gift";
    let compile_workspace = arguments.len() == 2 && arguments[0] == "--compile-workspace";
    let diff_workspace = arguments.len() == 3 && arguments[0] == "--diff-workspace";
    let verify_report = arguments.len() == 2 && arguments[0] == "--verify-report";
    let lsp_diagnostics = arguments.len() == 2 && arguments[0] == "--lsp-diagnostics";

    let result = if verify_report {
        let report_path = Path::new(&arguments[1]);
        read_bounded_file(report_path).and_then(|report_bytes| {
            match gift_author_kernel::kernel_checker::verify_compile_report_independently(&report_bytes) {
                Ok(verdict) => serde_json::to_vec(&verdict)
                    .map_err(|e| fail("OutputFailure", "", e.to_string())),
                Err(err) => Err(fail(
                    "KernelCheckFailed",
                    &report_path.to_string_lossy(),
                    err.to_string(),
                )),
            }
        })
    } else if lsp_diagnostics {
        let gift_path = Path::new(&arguments[1]);
        let uri = format!("file://{}", gift_path.to_string_lossy());
        read_bounded_file(gift_path).and_then(|gift_bytes| {
            let src = String::from_utf8(gift_bytes)
                .map_err(|_| fail("InvalidGiftSyntax", &uri, "源文件必须为有效 UTF-8 文本"))?;
            let notif = gift_author_kernel::lsp_bridge::lsp_diagnostics_notification(&uri, &src);
            serde_json::to_vec(&notif).map_err(|e| fail("OutputFailure", "", e.to_string()))
        })
    } else if compile_workspace {
        let dir_path = Path::new(&arguments[1]);
        gift_author_kernel::workspace_gift::compile_workspace_dir_json(dir_path).and_then(|output| {
            if output.len() >= gift_author_kernel::project_input::MAX_RESULT_BYTES {
                Err(fail("ResourceLimit", "", "Author result exceeds the transport budget"))
            } else {
                Ok(output)
            }
        })
    } else if diff_workspace {
        let old_dir = Path::new(&arguments[1]);
        let new_dir = Path::new(&arguments[2]);
        gift_author_kernel::workspace_gift::diff_workspace_dirs_json(old_dir, new_dir).and_then(|output| {
            if output.len() >= gift_author_kernel::project_input::MAX_RESULT_BYTES {
                Err(fail("ResourceLimit", "", "Author result exceeds the transport budget"))
            } else {
                Ok(output)
            }
        })
    } else if diff_gift {
        let old_path = Path::new(&arguments[1]);
        let new_path = Path::new(&arguments[2]);
        let old_locator = old_path.to_string_lossy().into_owned();
        let new_locator = new_path.to_string_lossy().into_owned();
        read_bounded_file(old_path)
            .and_then(|old_bytes| {
                read_bounded_file(new_path).and_then(|new_bytes| {
                    gift_author_kernel::rust_target::diff_gift_sources_json(
                        &old_locator,
                        &old_bytes,
                        &new_locator,
                        &new_bytes,
                    )
                })
            })
            .and_then(|output| {
                if output.len() >= reader::MAX_OUTPUT_BYTES {
                    Err(fail("ResourceLimit", "", "Author result exceeds the transport budget"))
                } else {
                    Ok(output)
                }
            })
    } else {
        let mut bytes = Vec::new();
        let max_input = if analyze || generate {
            gift_author_kernel::project_input::MAX_REQUEST_BYTES
        } else {
            MAX_SOURCE_BYTES
        };
        io::stdin()
            .take((max_input + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| fail("InputFailure", "", error.to_string()))
            .and_then(|_| {
                if !arguments.is_empty()
                    && !read_only
                    && !names_only
                    && !analyze
                    && !generate
                    && !emit_m0
                    && !emit_m0_rust_only
                    && !compile_gift
                {
                    return Err(fail(
                        "InputFailure",
                        "",
                        "Expected no argument, --read, --names, --analyze, --generate, --emit-m0, --emit-m0-rust-only, --compile-gift, --diff-gift <old.gift> <new.gift>, --compile-workspace <dir>, or --diff-workspace <old_dir> <new_dir>",
                    ));
                }
                if analyze {
                    gift_author_kernel::project_input::analyze_request(&bytes)
                } else if generate {
                    gift_author_kernel::project_input::generate_request(&bytes)
                } else if emit_m0 {
                    gift_author_kernel::rust_target::emit_m0_module_json(&bytes)
                } else if emit_m0_rust_only {
                    gift_author_kernel::rust_target::emit_m0_rust_only_module_json(&bytes)
                } else if compile_gift {
                    gift_author_kernel::rust_target::compile_gift_request_json(&bytes)
                } else if read_only {
                    reader::read(&bytes)
                        .and_then(|v| v.output())
                        .and_then(|v| serde_json::to_vec(&v).map_err(|e| fail("OutputFailure", "", e.to_string())))
                } else if names_only {
                    binding::analyze(&bytes)
                        .and_then(|v| serde_json::to_vec(&v).map_err(|e| fail("OutputFailure", "", e.to_string())))
                } else {
                    compile(&bytes)
                        .and_then(|v| serde_json::to_vec(&v).map_err(|e| fail("OutputFailure", "", e.to_string())))
                }
            })
            .and_then(|output| {
                if output.len()
                    >= if analyze || generate {
                        gift_author_kernel::project_input::MAX_RESULT_BYTES
                    } else {
                        reader::MAX_OUTPUT_BYTES
                    }
                {
                    Err(fail("ResourceLimit", "", "Author result exceeds the transport budget"))
                } else {
                    Ok(output)
                }
            })
    };

    let (output, code) = match result {
        Ok(output) => (Ok(output), 0),
        Err(diagnostic) => (
            serde_json::to_vec(&serde_json::json!({
                "schema": "gift.author-compilation-failure/1",
                "diagnostic": diagnostic
            })),
            1,
        ),
    };
    match output {
        Ok(mut output) => {
            output.push(b'\n');
            if io::stdout().lock().write_all(&output).is_err() {
                std::process::exit(2);
            }
        }
        Err(_) => std::process::exit(2),
    }
    std::process::exit(code);
}
