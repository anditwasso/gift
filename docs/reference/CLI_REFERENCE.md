> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/CLI_REFERENCE.md)

# Gift CLI Reference (`v0.2.0`)

Command, target, and flag reference for [`giftc`](../../bin/giftc/src/main.rs), [`gift-verifier`](../../bin/gift-verifier/src/main.rs), and [`gift-ops`](../../bin/gift-ops/src/main.rs). `just docs-check` verifies command and target keys, build target aliases and default filenames, and the verifier option keys and aliases against the dispatch source. The behavior descriptions are reviewed against those implementations. Normative design contracts live in [Clean Spec §08](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md).

## 1. Compiler CLI (`giftc`)

Global options: `--help` / `-h` / `help`, `--version` / `-V`. Non-zero exit (`ExitCode::FAILURE`) prints `error: <reason>` to `stderr`.

<a id="giftc-commands"></a>

| Subcommand | Exact Syntax & Flags | Behavior in `bin/giftc/src/main.rs` |
| --- | --- | --- |
| `build` | `giftc build <file.gift> [-o <path>] [--target <id>] [--wasm] [--no-opt] [--verify-diff]` | Compiles via the shared frontend and IR optimizer (unless `--no-opt`). Default target is `elf64`, or `wasm` when `--wasm` selects the default. The parent directory of `-o <path>` must exist. `--verify-diff` compares pre/post-optimization `UpqVm` return values and stdout with a 100,000-step budget and is skipped with `--no-opt`. On Unix, the CLI sets mode `0o755` for the direct ELF, AArch64 Mach-O, and `cranelift-exe` outputs. |
| `check` | `giftc check <file.gift> [--verify] [--emit-gfc3 <out.gfc3>]` | Runs lex -> LL(1) parse -> lower -> typeck -> per-fn mem & effect checks. Passing `--verify` or `--emit-gfc3` additionally runs demonstration obligation verification (`verify_module`) and optionally writes a `GFC3` file bound to `sha256(src)`. |
| `run` | `giftc run <file.gift> [--allow-net] [--allow-fs] [--allow-clock] [--allow-env] [--allow-ai]` | Executes compiled `UpqModule` inside deterministic `UpqVm` starting from deny-by-default `CapabilityGate::deny_all()`. Grants only explicitly passed `--allow-*` capability flags. Prints `stdout`, `exit=<n>`, and `steps=<n>`. |
| `verify` | `giftc verify <file.gift> [--emit-gfc3 <out.gfc3>]` | Always runs frontend + demonstration obligation check + `GFC3-v1` proof generation bound to `sha256(src)` (optionally writing to `--emit-gfc3`). See [TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md) and `GAP-V3-01` for exact claim limits. |
| `doctor` | `giftc doctor` | Runs in-memory smoke checks across all 9 linked compiler/runtime subsystems (`gift-ir` 16B `UpqNode`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen` ELF64/PE64/Wasm, `gift-runtime` `UpqVm`, `gift-lsp` MCP). |
| `test` | `giftc test` | Runs built-in Tier-2 DST `GFTREC01` determinism parity self-check across two `SimRuntime` instances seeded identically (`2026`). (Workspace Cargo tests use `just test`.) |
| `fmt` | `giftc fmt <file.gift> [--write \| -w] [--check]` | Formats source with canonical formatter. `--check` fails if formatting differs; `--write` / `-w` writes canonical output in place. |
| `doc` | `giftc doc <file.gift>` | Extracts module (`//!`) docs, item (`///`) docs, and doctests, rendering Markdown output. |
| `lint` | `giftc lint <file.gift>` | Runs `LintEngine::default()` static checks and reports finding count. |
| `fix` | `giftc fix <file.gift> [--write \| -w]` | Canonically formats source (`dry-run` unless `--write` / `-w`) and reports lint finding counts before/after. |
| `lsp` | `giftc lsp [--stdio]` | Runs JSON-RPC stdio LSP 3.17 daemon (`serve_lsp`) when given no extra flags or `--stdio`. |
| `debug` | `giftc debug --dap [--program <path>] \| --self-test` | Runs the Debug Adapter Protocol (DAP) stdio server (`--dap`, optional `--program <path>`) or executes the built-in 5-request DAP loopback self-test (`--self-test`). |
| `pkg` | `giftc pkg [init \| lock \| check] [dir]` | `init`: writes minimal `gift.toml` (`edition = "2026"`); `lock`: hashes `gift.toml` with SHA-256 into `gift.lock`; `check` (default, dir `.`): reports `gift.toml` / `gift.lock` presence. |
| `compat-check` | `giftc compat-check <baseline.gift> <candidate.gift>` | Checks public function signature compatibility: reports removed symbols, parameter-count shifts, and return-type changes. |
| `bindgen` | `giftc bindgen [--lang rust\|ts\|typescript\|py\|python\|wit] <file.gift> [-o <path>]` | Generates host interop bindings (`rust` default). Writes to `-o <path>` or prints to stdout. |
| `eject` | `giftc eject <file.gift> [-o <out_dir>] [optional Zone C ecosystem-crate flag]` | Emits a three-zone Rust 2024 workspace (`core_domain/`, `app_workflow/`, `host_runtime/`, default directory `ejected_rust0/`). The emitter consumes compiler-derived ranges and the CLI audits generated domain source. Passing the optional Zone C ecosystem-crate flag appends curated Zone C dependencies to `host_runtime/Cargo.toml`. The shared parser accepts `--lang` and echoes its value in status output. Workspace output is Rust for every accepted value. |
| `mcp` | `giftc mcp [--stdio \| <file.gift> [symbol]]` | `--stdio`: runs line-delimited JSON-RPC MCP server; `<file.gift>`: returns document check JSON; `<file.gift> <symbol>`: returns symbol hover JSON. |
| `inspect` | `giftc inspect <file.gift>` | Prints IR counts (`fn`, `block`, `UpqNode`), optimizer stats, George–Appel IRC hit rate/spills/coalesced moves, Pettis–Hansen hot/cold blocks, compiler-derived range records (Wall 1), and `PersistedCps` frame analysis. The independent verifier has its own entry point below. |

### Build Targets (`#build-targets`)

<a id="build-targets"></a>

| Canonical ID (`--target`) | Accepted Aliases | Default Output Filename | Backend Feature & Description |
| --- | --- | --- | --- |
| `elf64` | `elf64`, `linux-x86_64` | `a.out` | Direct Linux x86-64 ELF64 executable |
| `pe64` | `pe64`, `win64` | `a.exe` | Direct Windows x86-64 PE32+ executable |
| `aarch64` | `aarch64`, `aarch64-elf64`, `linux-aarch64` | `a.aarch64.out` | Direct Linux AArch64 ELF64 executable |
| `aarch64-macho64` | `aarch64-macho64`, `macho64`, `macos-arm64` | `a.macho64` | Direct macOS ARM64 Mach-O64 executable |
| `riscv64-elf64` | `riscv64-elf64`, `riscv64`, `rv64` | `a.riscv64.out` | Direct Linux RISC-V 64 ELF64 executable |
| `wasm` | `wasm`, `wasm32` | `a.wasm` | Direct Wasm32 1.0 binary (`wasm-wheels` default validates output) |
| `spirv` | `spirv`, `spv` | `a.spv` | Direct SPIR-V 1.6 Compute shader binary |
| `rust0` | `rust0` | `a_rust0.rs` | Single-crate Rust 2024 source. Emission uses [compiler-derived range evidence](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) where applicable. |
| `cranelift` | `cranelift`, `cranelift-x86_64` | `a.cranelift.o` | Cranelift x86-64 Linux ELF64 relocatable object (`cranelift-backend` default) |
| `cranelift-aarch64` | `cranelift-aarch64` | `a.cranelift.a64.o` | Cranelift AArch64 Linux ELF64 object (requires `--features cranelift-cross` on non-AArch64 hosts or full cross builds) |
| `cranelift-riscv64` | `cranelift-riscv64` | `a.cranelift.rv64.o` | Cranelift RISC-V 64 Linux ELF64 object (requires `--features cranelift-cross`) |
| `cranelift-exe` | `cranelift-exe` | `a.cranelift.out` | Host-native executable linked from a Cranelift object (`cranelift-backend` default) with `CC` (defaults to `cc`). Pass `-o <name>.exe` to run the output directly on Windows. |

## 2. Independent Wall 2 Verifier CLI (`gift-verifier`)

<a id="gift-verifier-options"></a>

| Option | Alias | Argument | Behavior |
| --- | --- | --- | --- |
| `--help` | `-h` | — | Prints usage. |
| `--version` | `-V` | — | Prints the crate version. |
| `--gates` | — | — | Lists gate assignments and their checkers. |
| `--self-test` | — | — | Exercises the embedded GFC3 certificate, microkernels and verdict mux on built-in fixtures. |
| `--verify-gfc3` | — | `<path>` | Executes Gate 1 and folds its receipt through the verdict mux. Requires `--artifact` or `--artifact-sha256`. |
| `--verify-zone-a` | — | `<path>` | Verifies raw Zone A Rust-0 source bytes via `gift-mk-src-za` (`verify_zone_a_raw_bytes`) and reports evidence and SHA-256. Cannot be combined with `--verify-gfc3` flags. |
| `--artifact` | — | `<file>` | With `--verify-gfc3`, hashes the caller-supplied file for input binding. Mutually exclusive with `--artifact-sha256`. |
| `--artifact-sha256` | — | `<hex64>` | With `--verify-gfc3`, uses the caller-supplied SHA-256 digest for input binding. Mutually exclusive with `--artifact`. |

## 3. Operations CLI (`gift-ops`)

Implemented in [`bin/gift-ops/src/main.rs`](../../bin/gift-ops/src/main.rs) (`--help`/`-h`, `--version`/`-V`). **Honest scope**: currently exercises built-in sample registries and metrics (`GAP-V3-04`):

<a id="gift-ops-commands"></a>

| Subcommand | Supported Flags | Output / Exercise |
| --- | --- | --- |
| `pkg` | *(none)* | Runs MVS over sample registry and prints `gfcas2_lock_digest` |
| `sysroot` | `[--target <triple>] [--std-count <n>]` | Verifies offline ABI sysroot key (defaults: `x86_64-unknown-linux-gnu`, `std_count = 58`) |
| `ddc` | *(none)* | Checks 6-way DDC agreement over canonical sample digest |
| `publish` | `[--pkg <name>]` | Generates sample content-addressed publish receipt (default `gift-workspace`) |
| `pitr` | *(none)* | Runs GDPR PITR tombstone scrub replay gate and prints post-scrub Merkle root |
| `chaos` | *(none)* | Executes 3 synthetic fault-injection scenarios (`gftrec01-wal-truncation`, `ambiguous-halt-partition`, `disk-full-checkpoint`) |
| `telemetry` | `[--format prometheus\|prom\|otlp\|json\|metrics\|sre]` | Exports sample liveness/readiness/DDC metrics (default `prometheus`) |
| `sbom` | `[--format spdx\|cyclonedx] [--root <name>]` | Emits deterministic JSON SBOM for sample registry (default `spdx`, root `gift-workspace`) |
| `calibrate` | *(none)* | Reports sample latency min/p50/p95/p99/max/mean in nanoseconds |
| `doctor` | `[--format text\|json]` | Runs binary version, TCB posture, and deterministic hash self-check (default `text`) |
| `probe` | `[--path /livez\|/readyz\|/metrics] [--boot] [--pending-shred] [--draining] [--deadlock]` | Renders Kubernetes `/livez`, `/readyz`, or Prometheus `/metrics` HTTP probe output (default `/readyz`) |
| `replay` | *(none)* | Verifies deterministic `GFTREC01` flight-recorder frames and tamper-rejection self-check |
