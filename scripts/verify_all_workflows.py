#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""12-Workflow Live End-to-End Acceptance Matrix for Gift (WF-01 .. WF-12).

Exercises the compiled `giftc` toolchain, live `rustc` / `cargo` Rust-0 output,
capability sandboxing, DAP 1.68 & LSP 3.17 Content-Length stdio protocols,
4 showcase applications, Tier-0 unit tests, and fail-closed negative sentinels
inside isolated `tempfile.TemporaryDirectory()` sandboxes.

Usage:
    PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/verify_all_workflows.py
    PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/verify_all_workflows.py --giftc target/debug/giftc
    PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/verify_all_workflows.py --json-report report.json
    PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/verify_all_workflows.py --json-report
"""

from __future__ import annotations

import argparse
import hashlib
from contextlib import contextmanager
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Callable, Iterator, Sequence

sys.dont_write_bytecode = True
os.environ["PYTHONDONTWRITEBYTECODE"] = "1"

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent
EXE_SUFFIX = ".exe" if sys.platform.startswith("win") else ""
DEFAULT_TIMEOUT_SECS = 120
CARGO_TIMEOUT_SECS = 600
PROTOCOL_TIMEOUT_SECS = 30
ACTIVE_COMMANDS: list[dict[str, Any]] = []
PENDING_ACTIONS: list[str] = []


class WorkflowAssertionError(AssertionError):
    """Raised when an end-to-end workflow expectation fails."""


def expect(condition: bool, message: str) -> None:
    """Unified fail-closed assertion helper for all E2E workflow checks."""
    if not condition:
        raise WorkflowAssertionError(message)


@dataclass(frozen=True)
class CommandResult:
    cmd: list[str]
    returncode: int
    stdout: str
    stderr: str
    elapsed_ms: int


@dataclass(frozen=True)
class WorkflowResult:
    id: str
    title: str
    passed: bool
    elapsed_ms: int
    detail: str
    commands: list[dict[str, Any]] = field(default_factory=list)
    pending_actions: list[str] = field(default_factory=list)


@dataclass(frozen=True)
class WorkflowSpec:
    id: str
    title: str
    runner: Callable[[Path, Path], str]


def _base_env(extra: dict[str, str] | None = None) -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    if extra:
        env.update(extra)
    return env


def run_cmd(
    cmd: Sequence[str],
    *,
    cwd: Path | None = None,
    stdin_text: str | None = None,
    env_extra: dict[str, str] | None = None,
    timeout: int = DEFAULT_TIMEOUT_SECS,
) -> CommandResult:
    """Run a subprocess without shell=True and capture deterministic output."""
    t0 = time.perf_counter()
    record: dict[str, Any] = {
        "argv": list(cmd), "cwd": str(cwd or REPO_ROOT), "status": "started",
    }
    ACTIVE_COMMANDS.append(record)
    try:
        proc = subprocess.run(
            list(cmd),
            cwd=str(cwd or REPO_ROOT),
            input=stdin_text,
            env=_base_env(env_extra),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        record.update(status=type(exc).__name__, elapsed_ms=int(round((time.perf_counter() - t0) * 1000)))
        raise
    elapsed_ms = int(round((time.perf_counter() - t0) * 1000))
    record.update({
        "status": "completed",
        "returncode": proc.returncode,
        "elapsed_ms": elapsed_ms,
        "stdout_sha256": hashlib.sha256(proc.stdout.encode("utf-8")).hexdigest(),
        "stderr_sha256": hashlib.sha256(proc.stderr.encode("utf-8")).hexdigest(),
    })
    return CommandResult(
        cmd=list(cmd),
        returncode=proc.returncode,
        stdout=proc.stdout,
        stderr=proc.stderr,
        elapsed_ms=elapsed_ms,
    )


def parse_json_output(raw: str, context: str) -> Any:
    """Parse JSON from command stdout, falling back to first/last JSON object line."""
    stripped = raw.strip()
    expect(bool(stripped), f"{context}: expected JSON output, got empty stdout")
    try:
        return json.loads(stripped)
    except json.JSONDecodeError:
        for line in reversed(stripped.splitlines()):
            candidate = line.strip()
            if candidate.startswith("{") or candidate.startswith("["):
                try:
                    return json.loads(candidate)
                except json.JSONDecodeError:
                    continue
    raise WorkflowAssertionError(f"{context}: invalid JSON output: {stripped[:300]}")


def sanitize_crate_name(gift_path: Path) -> str:
    """Mirror gift-cli `sanitize_crate_name` for direct `rustc` linking."""
    stem = gift_path.stem
    out_chars: list[str] = []
    for ch in stem:
        if ch.isascii() and ch.isalnum():
            out_chars.append(ch.lower())
        elif ch in ("_", "-"):
            out_chars.append("_")
    out = "".join(out_chars)
    if not out or out[0].isdigit():
        out = f"gift_{out}"
    return out


def assert_no_forbidden_rust0_arith_patterns(out_dir: Path, tag: str) -> None:
    """Strictly assert generated Rust-0 code has 0 `.expect("gift` and 0 `__gift_cold_arith_overflow`."""
    src_dir = out_dir / "src"
    expect(src_dir.is_dir(), f"{tag}: missing generated src/ directory at {src_dir}")
    rs_files = sorted(src_dir.rglob("*.rs"))
    expect(bool(rs_files), f"{tag}: no generated .rs files found under {src_dir}")
    expect_hits = 0
    cold_overflow_hits = 0
    for rs_file in rs_files:
        text = rs_file.read_text(encoding="utf-8")
        expect_hits += text.count('.expect("gift')
        cold_overflow_hits += text.count("__gift_cold_arith_overflow")
    expect(
        expect_hits == 0,
        f"{tag}: generated Rust-0 code contains {expect_hits} forbidden `.expect(\"gift` call(s)",
    )
    expect(
        cold_overflow_hits == 0,
        f"{tag}: generated Rust-0 code contains {cold_overflow_hits} forbidden `__gift_cold_arith_overflow` stub(s)",
    )


def compile_and_maybe_run_rust0(
    out_dir: Path,
    gift_entry: Path,
    sandbox: Path,
    *,
    run_binary: bool,
    tag: str,
) -> tuple[int, str]:
    """Compile the emitted Rust-0 library and, when present, its native binary."""
    lib_rs = out_dir / "src" / "lib.rs"
    main_rs = out_dir / "src" / "main.rs"
    expect(lib_rs.is_file(), f"{tag}: missing emitted {lib_rs}")
    expect(
        main_rs.is_file() == run_binary,
        f"{tag}: expected main.rs presence={run_binary}, found {main_rs.is_file()}",
    )

    crate_name = sanitize_crate_name(gift_entry)
    rlib_path = sandbox / f"lib{crate_name}_{tag}.rlib"
    bin_path = sandbox / f"bin_{crate_name}_{tag}{EXE_SUFFIX}"

    res_lib = run_cmd(
        [
            "rustc",
            "--edition",
            "2024",
            "--deny",
            "warnings",
            "--crate-type",
            "lib",
            "--crate-name",
            crate_name,
            str(lib_rs),
            "-o",
            str(rlib_path),
        ],
        cwd=out_dir,
    )
    expect(
        res_lib.returncode == 0,
        f"{tag}: rustc lib compile failed (exit {res_lib.returncode}): {res_lib.stderr}",
    )

    if not run_binary:
        return 0, ""

    res_bin = run_cmd(
        [
            "rustc",
            "--edition",
            "2024",
            "--deny",
            "warnings",
            "--crate-type",
            "bin",
            "--crate-name",
            f"{crate_name}_bin",
            "--extern",
            f"{crate_name}={rlib_path}",
            str(main_rs),
            "-o",
            str(bin_path),
        ],
        cwd=out_dir,
    )
    expect(
        res_bin.returncode == 0,
        f"{tag}: rustc bin compile failed (exit {res_bin.returncode}): {res_bin.stderr}",
    )

    res_run = run_cmd([str(bin_path)], cwd=out_dir)
    return res_run.returncode, res_run.stdout.strip()


def encode_content_length_frame(payload: dict[str, Any]) -> bytes:
    """Encode a JSON-RPC / DAP payload with exact Content-Length framing."""
    body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    header = f"Content-Length: {len(body)}\r\n\r\n".encode("ascii")
    return header + body


def read_content_length_frame(stream: Any, context: str) -> dict[str, Any]:
    """Read one Content-Length framed JSON message from a binary stdout pipe."""
    print(f"[FRAME] waiting: {context}", file=sys.stderr, flush=True)
    content_length: int | None = None
    while True:
        raw_line = stream.readline()
        expect(bool(raw_line), f"{context}: unexpected EOF while reading frame headers")
        line = raw_line.decode("ascii", errors="strict").rstrip("\r\n")
        if line == "":
            break
        if line.lower().startswith("content-length:"):
            _, val = line.split(":", 1)
            content_length = int(val.strip())
    expect(
        content_length is not None and content_length > 0,
        f"{context}: missing or invalid Content-Length header",
    )
    assert content_length is not None
    buf = bytearray()
    while len(buf) < content_length:
        chunk = stream.read(content_length - len(buf))
        expect(bool(chunk), f"{context}: unexpected EOF inside {content_length}-byte frame body")
        buf.extend(chunk)
    message = json.loads(buf.decode("utf-8"))
    frame_identity = {
        key: message[key]
        for key in ("type", "command", "event", "method", "request_seq", "id")
        if key in message
    }
    print(f"[FRAME] received: {context}: {frame_identity}", file=sys.stderr, flush=True)
    return message


@contextmanager
def bounded_protocol_session(proc: subprocess.Popen[bytes], context: str) -> Iterator[None]:
    """Bound a blocking stdio protocol session and always reap its child process."""
    timed_out = threading.Event()

    def terminate_child() -> None:
        timed_out.set()
        if proc.poll() is None:
            try:
                proc.kill()
            except OSError:
                pass

    timer = threading.Timer(PROTOCOL_TIMEOUT_SECS, terminate_child)
    timer.daemon = True
    timer.start()
    try:
        yield
    except Exception as exc:
        if timed_out.is_set():
            raise WorkflowAssertionError(
                f"{context} did not complete within {PROTOCOL_TIMEOUT_SECS}s"
            ) from exc
        raise
    else:
        expect(not timed_out.is_set(), f"{context} did not complete within {PROTOCOL_TIMEOUT_SECS}s")
    finally:
        timer.cancel()
        if proc.poll() is None:
            try:
                proc.kill()
            except OSError:
                pass
            proc.wait(timeout=5)


def send_and_collect_dap(
    proc: subprocess.Popen[bytes],
    request: dict[str, Any],
    *,
    expect_events: int = 0,
) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    """Send a DAP request and collect its matching response plus trailing events."""
    assert proc.stdin is not None and proc.stdout is not None
    req_seq = request["seq"]
    cmd = request["command"]
    proc.stdin.write(encode_content_length_frame(request))
    proc.stdin.flush()

    response: dict[str, Any] | None = None
    events: list[dict[str, Any]] = []
    while response is None or (
        response.get("success") is not False and len(events) < expect_events
    ):
        msg = read_content_length_frame(proc.stdout, f"DAP:{cmd}")
        if msg.get("type") == "response" and msg.get("request_seq") == req_seq:
            response = msg
        elif msg.get("type") == "event":
            events.append(msg)
        else:
            events.append(msg)
    return response, events


def resolve_giftc_binary(explicit_path: str | None) -> Path:
    """Use an explicit binary override or build the repository's current `giftc`."""
    if explicit_path:
        candidate = Path(explicit_path)
        if not candidate.is_absolute():
            candidate = (REPO_ROOT / candidate).resolve()
        expect(candidate.is_file(), f"specified --giftc binary not found: {candidate}")
        return candidate

    bin_name = f"giftc{EXE_SUFFIX}"
    target_dir_env = os.environ.get("CARGO_TARGET_DIR")
    search_roots: list[Path] = []
    if target_dir_env:
        td = Path(target_dir_env)
        search_roots.extend([td / "debug" / bin_name, td / "release" / bin_name])
    search_roots.extend(
        [
            REPO_ROOT / "target" / "debug" / bin_name,
            REPO_ROOT / "target" / "release" / bin_name,
        ]
    )
    print("[BUILD] cargo build --locked -p gift-cli", file=sys.stderr, flush=True)
    build_res = run_cmd(
        ["cargo", "build", "--locked", "-p", "gift-cli"],
        cwd=REPO_ROOT,
        timeout=CARGO_TIMEOUT_SECS,
    )
    expect(
        build_res.returncode == 0,
        f"cargo build --locked -p gift-cli failed (exit {build_res.returncode}): {build_res.stderr}",
    )
    for candidate in search_roots:
        if candidate.is_file():
            return candidate
    which_hit = shutil.which("giftc")
    expect(which_hit is not None, "failed to locate built giftc binary after cargo build")
    assert which_hit is not None
    return Path(which_hit)


# ============================================================================
# WF-01 .. WF-12 Workflow Implementations
# ============================================================================


def wf_01_cli_help(giftc: Path, _sandbox: Path) -> str:
    """WF-01: 2-tier CLI help (`giftc --help`, `--help-all`, namespaces, subcommands)."""
    tier1_cmds = [["--help"], ["--help-all"], ["--version"]]
    tier2_namespaces = [["pkg", "--help"], ["ops", "--help"], ["graph", "--help"], ["dev", "--help"]]
    subcommands = [
        "new",
        "init",
        "check",
        "run",
        "build",
        "test",
        "watch",
        "repl",
        "debug",
        "fmt",
        "doc",
        "lsp",
        "verify",
        "doctor",
        "docs-sync",
        "eject-workspace",
    ]
    checked = 0
    for args in [*tier1_cmds, *tier2_namespaces]:
        res = run_cmd([str(giftc), *args])
        expect(res.returncode == 0, f"giftc {' '.join(args)} failed (exit {res.returncode}): {res.stderr}")
        expect(bool(res.stdout.strip()), f"giftc {' '.join(args)} emitted empty stdout")
        checked += 1

    for sub in subcommands:
        res = run_cmd([str(giftc), sub, "--help"])
        expect(res.returncode == 0, f"giftc {sub} --help failed (exit {res.returncode}): {res.stderr}")
        expect(bool(res.stdout.strip()), f"giftc {sub} --help emitted empty stdout")
        checked += 1
    return f"{checked} help/version probes exited 0"


def wf_02_templates_init_build_rustc(giftc: Path, sandbox: Path) -> str:
    """WF-02: Exercise both scaffold commands and record target execution gaps."""
    templates = (
        ("app", "src/main.gift", True),
        ("lib", "src/lib.gift", False),
        ("service", "src/main.gift", True),
        ("embedded", "src/main.gift", False),
        ("wasm", "src/main.gift", False),
    )
    for command in ("new", "init"):
        for tpl, entry_rel, is_bin in templates:
            name = f"demo_{command}_{tpl}"
            proj_dir = sandbox / name
            scaffold_args = [str(giftc), command]
            if command == "new":
                scaffold_args.append(name)
            else:
                scaffold_args.extend([str(proj_dir), "--name", name])
            scaffold_args.extend(["--template", tpl, "--json"])
            init_res = run_cmd(scaffold_args, cwd=sandbox)
            expect(init_res.returncode == 0, f"{command} {tpl} failed: {init_res.stderr}")
            init_json = parse_json_output(init_res.stdout, f"{command} {tpl}")
            expect(init_json.get("ok") is True, f"{command} {tpl} ok != true: {init_json}")
            expect((proj_dir / "gift.toml").is_file(), f"{name}: missing gift.toml")
            expect((proj_dir / ".vscode" / "settings.json").is_file(), f"{name}: missing vscode settings")
            expect((proj_dir / ".vscode" / "launch.json").is_file(), f"{name}: missing vscode launch")

            entry_path = proj_dir / entry_rel
            expect(entry_path.is_file(), f"{name}: missing {entry_rel}")
            chk_res = run_cmd([str(giftc), "check", str(entry_path), "--json"])
            expect(chk_res.returncode == 0, f"check {name} failed: {chk_res.stdout} {chk_res.stderr}")
            chk_json = parse_json_output(chk_res.stdout, f"check {name}")
            expect(chk_json.get("ok") is True, f"check {name} ok != true")

            out_dir = sandbox / f"build_{name}"
            bld_res = run_cmd([str(giftc), "build", str(entry_path), "--out", str(out_dir)])
            expect(bld_res.returncode == 0, f"build {name} failed: {bld_res.stderr}")
            assert_no_forbidden_rust0_arith_patterns(out_dir, f"wf02_{name}")
            rc, _ = compile_and_maybe_run_rust0(
                out_dir, entry_path, sandbox, run_binary=is_bin, tag=f"wf02_{name}",
            )
            expect(rc == 0, f"{name}: compiled binary exited with {rc}")

    return (
        "10/10 scaffold projects checked, verified 0 `.expect(\"gift` / 0 `__gift_cold_arith_overflow`, "
        "and compiled cleanly; 4 native binaries executed"
    )


def wf_03_eject_workspace_cargo_check(giftc: Path, sandbox: Path) -> str:
    """WF-03: `giftc eject-workspace` 3-Zone workspace generation -> live `cargo check` (0 warnings)."""
    eject_dir = sandbox / "ejected_ws"
    source = sandbox / "projection_input.gift"
    source.write_text(
        "fn semantic_value() -> Int {\n  37\n}\n"
        "fn main() -> Int {\n  semantic_value()\n}\n",
        encoding="utf-8", newline="\n",
    )
    res = run_cmd(
        [
            str(giftc),
            "eject-workspace",
            "--source",
            str(source),
            "--out",
            str(eject_dir),
        ]
    )
    expect(res.returncode == 0, f"eject-workspace failed: {res.stderr}")
    payload = parse_json_output(res.stdout, "eject-workspace")
    expect(payload.get("ok") is True, f"eject-workspace ok != true: {payload}")
    data = payload.get("data", {})
    expect((eject_dir / "Cargo.toml").is_file(), "missing ejected Cargo.toml")
    metadata_result = run_cmd(
        ["cargo", "metadata", "--no-deps", "--format-version", "1", "--manifest-path", str(eject_dir / "Cargo.toml")],
        cwd=eject_dir, timeout=CARGO_TIMEOUT_SECS,
    )
    expect(metadata_result.returncode == 0, f"generated Cargo metadata failed: {metadata_result.stderr}")
    metadata = parse_json_output(metadata_result.stdout, "generated Cargo metadata")
    members = set(metadata["workspace_members"])
    packages = {package["name"]: package for package in metadata["packages"] if package["id"] in members}
    expected_edges = {
        "core_domain": set(), "app_workflow": set(),
        "host_runtime": {"core_domain"},
    }
    expect(set(packages) == set(expected_edges), f"unexpected generated packages: {sorted(packages)}")
    for name, dependencies in expected_edges.items():
        actual = {dependency["name"] for dependency in packages[name]["dependencies"]}
        expect(actual == dependencies, f"{name}: expected dependencies {sorted(dependencies)}, got {sorted(actual)}")

    cargo_res = run_cmd(
        ["cargo", "check", "--manifest-path", str(eject_dir / "Cargo.toml")],
        cwd=eject_dir,
        env_extra={"RUSTFLAGS": "-D warnings"},
        timeout=CARGO_TIMEOUT_SECS,
    )
    expect(
        cargo_res.returncode == 0,
        f"cargo check on ejected workspace failed (exit {cargo_res.returncode}): {cargo_res.stderr}",
    )
    expect(
        "warning:" not in cargo_res.stderr.lower(),
        f"ejected workspace emitted compiler warnings: {cargo_res.stderr}",
    )
    run_result = run_cmd(
        ["cargo", "run", "--quiet", "--manifest-path", str(eject_dir / "crates" / "host_runtime" / "Cargo.toml")],
        cwd=eject_dir, env_extra={"RUSTFLAGS": "-D warnings"}, timeout=CARGO_TIMEOUT_SECS,
    )
    expect(run_result.returncode == 0, f"ejected source execution failed: {run_result.stderr}")
    expect(run_result.stdout.strip() == "37", f"ejected source returned {run_result.stdout!r}, expected 37")
    return f"3-zone source projection ({data.get('file_count')} files) compiled cleanly and returned 37"


def wf_04_run_capability_sandbox(giftc: Path, sandbox: Path) -> str:
    """WF-04: `giftc run` capability sandbox (pure OK; effectful fail-closed; --allow-* OK)."""
    pure_file = sandbox / "pure.gift"
    pure_file.write_text("fn main() -> Int {\n  42\n}\n", encoding="utf-8", newline="\n")
    pure_res = run_cmd([str(giftc), "run", str(pure_file)])
    expect(pure_res.returncode == 0, f"pure giftc run failed: {pure_res.stderr}")
    expect(pure_res.stdout.strip() == "42", f"expected pure output 42, got {pure_res.stdout!r}")

    net_file = sandbox / "net_app.gift"
    net_file.write_text("bind std.net\nfn main() -> Int {\n  99\n}\n", encoding="utf-8", newline="\n")
    net_denied = run_cmd([str(giftc), "run", str(net_file)])
    expect(net_denied.returncode != 0, "effectful std.net must fail closed by default")
    expect(
        "E-SEC-CAPABILITY-DENIED" in net_denied.stderr,
        f"expected E-SEC-CAPABILITY-DENIED for std.net, got: {net_denied.stderr}",
    )

    net_allowed = run_cmd([str(giftc), "run", str(net_file), "--allow-net=api.example.com"])
    expect(net_allowed.returncode == 0, f"--allow-net failed: {net_allowed.stderr}")
    expect(net_allowed.stdout.strip() == "99", f"expected 99, got {net_allowed.stdout!r}")

    fs_file = sandbox / "fs_app.gift"
    fs_file.write_text("bind std.fs\nfn main() -> Int {\n  7\n}\n", encoding="utf-8", newline="\n")
    fs_denied = run_cmd([str(giftc), "run", str(fs_file)])
    expect(fs_denied.returncode != 0, "effectful std.fs must fail closed by default")
    expect(
        "E-SEC-CAPABILITY-DENIED" in fs_denied.stderr,
        f"expected E-SEC-CAPABILITY-DENIED for std.fs, got: {fs_denied.stderr}",
    )

    fs_allowed = run_cmd([str(giftc), "run", str(fs_file), "--allow-read"])
    expect(fs_allowed.returncode == 0, f"--allow-read failed: {fs_allowed.stderr}")
    expect(fs_allowed.stdout.strip() == "7", f"expected 7, got {fs_allowed.stdout!r}")

    return "pure ok (42); std.net & std.fs fail-closed by default and pass with --allow-*"


def wf_05_watch_once_json(giftc: Path, sandbox: Path) -> str:
    """WF-05: `giftc watch --once --json` emits valid JSON diagnostic structure."""
    ok_ws = sandbox / "watch_ok"
    (ok_ws / "src").mkdir(parents=True, exist_ok=True)
    (ok_ws / "src" / "main.gift").write_text(
        "fn main() -> Int {\n  123\n}\n", encoding="utf-8", newline="\n"
    )
    ok_res = run_cmd([str(giftc), "watch", str(ok_ws), "--once", "--json"])
    expect(ok_res.returncode == 0, f"watch --once --json failed: {ok_res.stderr}")
    ok_rep = parse_json_output(ok_res.stdout, "watch ok")
    for key in (
        "revision",
        "changed_files",
        "checked_files",
        "error_count",
        "elapsed_ms",
        "early_cutoff_count",
        "diagnostics",
    ):
        expect(key in ok_rep, f"watch JSON missing key `{key}`: {ok_rep}")
    expect(ok_rep["checked_files"] >= 1, f"expected checked_files >= 1: {ok_rep}")
    expect(ok_rep["error_count"] == 0, f"expected error_count == 0: {ok_rep}")
    expect(ok_rep["diagnostics"] == [], f"expected empty diagnostics: {ok_rep}")

    bad_ws = sandbox / "watch_bad"
    (bad_ws / "src").mkdir(parents=True, exist_ok=True)
    (bad_ws / "src" / "broken.gift").write_text(
        "@inline\nfn bad() -> Int {\n  let x = 1;\n  x\n}\n",
        encoding="utf-8",
        newline="\n",
    )
    bad_res = run_cmd([str(giftc), "watch", str(bad_ws), "--once", "--json"])
    expect(bad_res.returncode != 0, "watch on broken workspace must exit non-zero")
    bad_rep = parse_json_output(bad_res.stdout, "watch bad")
    expect(bad_rep["error_count"] >= 1, f"expected error_count >= 1: {bad_rep}")
    expect(len(bad_rep["diagnostics"]) >= 1, f"expected non-empty diagnostics: {bad_rep}")
    return "watch --once --json verified on clean (0 errors) and broken (>=1 diagnostics) workspaces"


def wf_06_repl_and_exit_codes(giftc: Path, sandbox: Path) -> str:
    """WF-06: `giftc repl` (--batch piped stdin + --eval if present) and exit codes 0/1/2/3."""
    help_res = run_cmd([str(giftc), "repl", "--help"])
    expect(help_res.returncode == 0, f"repl --help failed: {help_res.stderr}")

    transcript = "\n".join(
        [
            "fn add_one(n: Int) -> Int {",
            "  n + 1",
            "}",
            "fn safe_val(v: Int) -> Outcome<Int, Text> {",
            "  check v >= 0 else .Err(\"neg\")",
            "  Ok(v)",
            "}",
            "bind x = 5",
            "add_one(x)",
            ":type safe_val",
            ":effects add_one(x)",
            ":quit",
            "",
        ]
    )
    batch_res = run_cmd([str(giftc), "repl", "--batch"], stdin_text=transcript)
    expect(batch_res.returncode == 0, f"repl --batch failed: {batch_res.stderr}")
    expect("bound `x` = 5" in batch_res.stdout, f"missing `bound x = 5`: {batch_res.stdout}")
    expect("=> 6" in batch_res.stdout, f"missing `=> 6`: {batch_res.stdout}")
    expect("Outcome<Int, Text>" in batch_res.stdout, f"missing Outcome signature: {batch_res.stdout}")
    expect("Pure (Zone A)" in batch_res.stdout, f"missing Pure (Zone A): {batch_res.stdout}")

    if "--eval" in help_res.stdout:
        eval_res = run_cmd([str(giftc), "repl", "--eval", "bind x: Int = 5\nx + 1"])
        expect(eval_res.returncode == 0, f"repl --eval failed: {eval_res.stderr}")

    # Exit code 0: valid check
    ok_gift = sandbox / "exit0.gift"
    ok_gift.write_text("fn main() -> Int {\n  1\n}\n", encoding="utf-8", newline="\n")
    ex0 = run_cmd([str(giftc), "check", str(ok_gift)])
    expect(ex0.returncode == 0, f"expected exit 0, got {ex0.returncode}")

    # Exit code 1: domain/compile failure
    bad_gift = sandbox / "exit1.gift"
    bad_gift.write_text("fn bad(flag: Bool) -> Int {\n  flag\n}\n", encoding="utf-8", newline="\n")
    ex1 = run_cmd([str(giftc), "check", str(bad_gift)])
    expect(ex1.returncode == 1, f"expected exit 1, got {ex1.returncode}")

    # Exit code 2: CLI usage error
    ex2 = run_cmd([str(giftc), "check"])
    expect(ex2.returncode == 2, f"expected exit 2, got {ex2.returncode}")

    # Exit code 3: REPL command-level argument/configuration error.
    # This is the owned CLI contract; compiling a no-entrypoint module and
    # running its generated Rust binary does not exercise giftc's exit-code API.
    ex3 = run_cmd([str(giftc), "repl", "--eval="])
    expect(ex3.returncode == 3, f"expected REPL CLI exit 3, got {ex3.returncode}: {ex3.stderr}")
    expect(
        "E-REPL-CLI-ARG" in ex3.stderr,
        f"exit 3 did not carry the registered REPL argument diagnostic: {ex3.stderr}",
    )

    return "repl --batch (bind, Outcome<Int, Text>, :type, :effects, :quit) + exit codes 0/1/2/3 verified"


def wf_07_dap_stdio_framing(giftc: Path, _sandbox: Path) -> str:
    """WF-07: DAP 1.68 Content-Length stdio session on the supported branching example."""
    target = REPO_ROOT / "examples" / "basics" / "02_branch_and_checked_math.gift"
    expect(target.is_file(), f"missing DAP target file: {target}")

    proc = subprocess.Popen(
        [str(giftc), "debug", "--dap", str(target)],
        cwd=str(REPO_ROOT),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=_base_env(),
    )
    with bounded_protocol_session(proc, "DAP 1.68 session"):
        resp_init, ev_init = send_and_collect_dap(
            proc,
            {"seq": 1, "type": "request", "command": "initialize"},
            expect_events=1,
        )
        expect(resp_init.get("success") is True, f"DAP initialize failed: {resp_init}")
        caps = resp_init.get("body", {})
        expect(caps.get("supportsStepBack") is True, f"DAP missing supportsStepBack: {caps}")
        expect(
            any(e.get("event") == "initialized" for e in ev_init),
            f"DAP missing initialized event: {ev_init}",
        )

        resp_bp, _ = send_and_collect_dap(
            proc,
            {
                "seq": 2,
                "type": "request",
                "command": "setBreakpoints",
                "arguments": {
                    "source": {"path": str(target)},
                    "breakpoints": [{"line": 13}],
                },
            },
        )
        expect(resp_bp.get("success") is True, f"DAP setBreakpoints failed: {resp_bp}")
        bps = resp_bp.get("body", {}).get("breakpoints", [])
        expect(
            len(bps) == 1 and bps[0].get("verified") is True,
            f"DAP must bind a breakpoint for its preloaded source before launch: {bps}",
        )

        resp_launch, ev_launch = send_and_collect_dap(
            proc,
            {
                "seq": 3,
                "type": "request",
                "command": "launch",
                "arguments": {"program": str(target)},
            },
            expect_events=1,
        )
        expect(resp_launch.get("success") is True, f"DAP launch failed: {resp_launch}")
        expect(
            any(e.get("event") == "stopped" for e in ev_launch),
            f"DAP launch missing stopped event: {ev_launch}",
        )

        resp_bp_bound, _ = send_and_collect_dap(
            proc,
            {
                "seq": 4,
                "type": "request",
                "command": "setBreakpoints",
                "arguments": {
                    "source": {"path": str(target)},
                    "breakpoints": [{"line": 13}],
                },
            },
        )
        expect(resp_bp_bound.get("success") is True, f"DAP setBreakpoints after launch failed: {resp_bp_bound}")
        bound_bps = resp_bp_bound.get("body", {}).get("breakpoints", [])
        expect(
            len(bound_bps) == 1 and bound_bps[0].get("verified") is True,
            f"DAP loaded source breakpoint was not verified: {bound_bps}",
        )

        resp_cfg, _ = send_and_collect_dap(
            proc,
            {"seq": 5, "type": "request", "command": "configurationDone"},
        )
        expect(resp_cfg.get("success") is True, f"DAP configurationDone failed: {resp_cfg}")

        resp_next, ev_next = send_and_collect_dap(
            proc,
            {"seq": 6, "type": "request", "command": "next", "arguments": {"threadId": 1}},
            expect_events=1,
        )
        expect(resp_next.get("success") is True, f"DAP next failed: {resp_next}")
        expect(bool(ev_next), "DAP next emitted no event")

        resp_stack, _ = send_and_collect_dap(
            proc,
            {"seq": 7, "type": "request", "command": "stackTrace", "arguments": {"threadId": 1}},
        )
        expect(resp_stack.get("success") is True, f"DAP stackTrace failed: {resp_stack}")
        frames = resp_stack.get("body", {}).get("stackFrames", [])
        expect(len(frames) >= 1, f"DAP empty stackFrames: {resp_stack}")

        resp_vars, _ = send_and_collect_dap(
            proc,
            {
                "seq": 8,
                "type": "request",
                "command": "variables",
                "arguments": {"variablesReference": 2},
            },
        )
        expect(resp_vars.get("success") is True, f"DAP variables failed: {resp_vars}")
        expect(
            isinstance(resp_vars.get("body", {}).get("variables"), list),
            f"DAP variables not a list: {resp_vars}",
        )

        resp_rev, ev_rev = send_and_collect_dap(
            proc,
            {
                "seq": 9,
                "type": "request",
                "command": "reverseContinue",
                "arguments": {"threadId": 1},
            },
            expect_events=1,
        )
        expect(resp_rev.get("success") is True, f"DAP reverseContinue failed: {resp_rev}")
        expect(
            any(e.get("event") == "stopped" for e in ev_rev),
            f"DAP reverseContinue missing stopped event: {ev_rev}",
        )

        resp_gt, _ = send_and_collect_dap(
            proc,
            {
                "seq": 10,
                "type": "request",
                "command": "gotoTargets",
                "arguments": {"source": {"path": str(target)}},
            },
        )
        expect(resp_gt.get("success") is True, f"DAP gotoTargets failed: {resp_gt}")
        targets = resp_gt.get("body", {}).get("targets", [])
        target_id = targets[0]["id"] if targets else 0

        resp_goto, ev_goto = send_and_collect_dap(
            proc,
            {
                "seq": 11,
                "type": "request",
                "command": "goto",
                "arguments": {"threadId": 1, "targetId": target_id},
            },
            expect_events=1,
        )
        expect(resp_goto.get("success") is True, f"DAP goto failed: {resp_goto}")
        expect(
            any(e.get("event") == "stopped" and e.get("body", {}).get("reason") == "goto" for e in ev_goto),
            f"DAP goto missing stopped(reason=goto): {ev_goto}",
        )

        resp_disc, _ = send_and_collect_dap(
            proc,
            {"seq": 12, "type": "request", "command": "disconnect"},
        )
        expect(resp_disc.get("success") is True, f"DAP disconnect failed: {resp_disc}")

        _, stderr_bytes = proc.communicate(timeout=15)
        expect(
            proc.returncode == 0,
            f"DAP process exited with {proc.returncode}: {stderr_bytes.decode('utf-8', errors='replace')}",
        )
    return "DAP 1.68 session (initialize -> setBreakpoints -> launch -> stackTrace -> variables -> reverseContinue -> goto -> disconnect) passed"


def wf_08_lsp_stdio_framing(giftc: Path, _sandbox: Path) -> str:
    """WF-08: LSP 3.17 Content-Length stdio framing (initialize -> didOpen -> hover -> documentSymbol -> shutdown -> exit)."""
    sample_path = REPO_ROOT / "examples" / "basics" / "02_branch_and_checked_math.gift"
    sample_src = sample_path.read_text(encoding="utf-8")
    doc_uri = sample_path.as_uri()
    sample_lines = sample_src.splitlines()
    hover_line = next(
        index for index, line in enumerate(sample_lines) if "amount: Int" in line
    )
    hover_char = sample_lines[hover_line].index("Int") + 1

    proc = subprocess.Popen(
        [str(giftc), "lsp"],
        cwd=str(REPO_ROOT),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=_base_env(),
    )
    with bounded_protocol_session(proc, "LSP 3.17 session"):
        assert proc.stdin is not None and proc.stdout is not None

        # 1. initialize
        proc.stdin.write(
            encode_content_length_frame(
                {
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {"processId": None, "rootUri": None, "capabilities": {}},
                }
            )
        )
        proc.stdin.flush()
        init_resp = read_content_length_frame(proc.stdout, "LSP:initialize")
        expect(init_resp.get("id") == 1, f"LSP initialize id mismatch: {init_resp}")
        caps = init_resp.get("result", {}).get("capabilities", {})
        expect(caps.get("hoverProvider") is True, f"LSP missing hoverProvider: {caps}")
        expect(caps.get("documentSymbolProvider") is True, f"LSP missing documentSymbolProvider: {caps}")

        # 2. initialized + textDocument/didOpen
        proc.stdin.write(
            encode_content_length_frame({"jsonrpc": "2.0", "method": "initialized", "params": {}})
        )
        proc.stdin.write(
            encode_content_length_frame(
                {
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": doc_uri,
                            "languageId": "gift",
                            "version": 1,
                            "text": sample_src,
                        }
                    },
                }
            )
        )
        proc.stdin.flush()
        diag_note = read_content_length_frame(proc.stdout, "LSP:publishDiagnostics")
        expect(
            diag_note.get("method") == "textDocument/publishDiagnostics",
            f"expected publishDiagnostics, got: {diag_note}",
        )
        expect(
            diag_note.get("params", {}).get("diagnostics") == [],
            f"expected 0 diagnostics on valid example, got: {diag_note}",
        )

        # 3. textDocument/hover on `Int` in the supported branching example.
        proc.stdin.write(
            encode_content_length_frame(
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "textDocument/hover",
                    "params": {
                        "textDocument": {"uri": doc_uri},
                        "position": {"line": hover_line, "character": hover_char},
                    },
                }
            )
        )
        proc.stdin.flush()
        hover_resp = read_content_length_frame(proc.stdout, "LSP:hover")
        expect(hover_resp.get("id") == 2, f"LSP hover id mismatch: {hover_resp}")
        hover_contents = hover_resp.get("result", {}).get("contents", {})
        expect(bool(hover_contents.get("value")), f"LSP hover returned empty markdown: {hover_resp}")

        # 4. textDocument/documentSymbol
        proc.stdin.write(
            encode_content_length_frame(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "textDocument/documentSymbol",
                    "params": {"textDocument": {"uri": doc_uri}},
                }
            )
        )
        proc.stdin.flush()
        sym_resp = read_content_length_frame(proc.stdout, "LSP:documentSymbol")
        expect(sym_resp.get("id") == 3, f"LSP documentSymbol id mismatch: {sym_resp}")
        symbols = sym_resp.get("result", [])
        symbol_names = {symbol.get("name") for symbol in symbols if isinstance(symbol, dict)}
        expect(
            {"max_fee", "main"}.issubset(symbol_names),
            f"LSP documentSymbol omitted declared functions: {sym_resp}",
        )

        # 5. shutdown + exit
        proc.stdin.write(
            encode_content_length_frame(
                {"jsonrpc": "2.0", "id": 4, "method": "shutdown", "params": None}
            )
        )
        proc.stdin.flush()
        shutdown_resp = read_content_length_frame(proc.stdout, "LSP:shutdown")
        expect(shutdown_resp.get("id") == 4 and shutdown_resp.get("result") is None, f"LSP shutdown mismatch: {shutdown_resp}")

        proc.stdin.write(
            encode_content_length_frame({"jsonrpc": "2.0", "method": "exit", "params": None})
        )
        proc.stdin.flush()

        _, stderr_bytes = proc.communicate(timeout=15)
        expect(
            proc.returncode == 0,
            f"LSP process exited with {proc.returncode}: {stderr_bytes.decode('utf-8', errors='replace')}",
        )
    return "LSP 3.17 session (initialize -> didOpen -> publishDiagnostics -> hover -> documentSymbol -> shutdown -> exit) passed"


def wf_09_maintenance_commands(giftc: Path, sandbox: Path) -> str:
    """WF-09: Toolchain maintenance commands: `fmt`, `doc`, `doctor`, `verify`, `docs-sync`."""
    # 1. fmt + fmt --check
    fmt_file = sandbox / "fmt_sample.gift"
    fmt_file.write_text("fn main() -> Int {\n1 + 2\n}\n", encoding="utf-8", newline="\n")
    fmt_res = run_cmd([str(giftc), "fmt", str(fmt_file)])
    expect(fmt_res.returncode == 0, f"giftc fmt failed: {fmt_res.stderr}")
    fmt_chk = run_cmd([str(giftc), "fmt", "--check", str(fmt_file)])
    expect(fmt_chk.returncode == 0, f"giftc fmt --check failed: {fmt_chk.stderr}")

    # 2. doc
    doc_src = REPO_ROOT / "examples" / "basics" / "01_ledger_transfer.gift"
    doc_out = sandbox / "docs_out"
    doc_res = run_cmd([str(giftc), "doc", str(doc_src), "--out", str(doc_out)])
    expect(doc_res.returncode == 0, f"giftc doc failed: {doc_res.stderr}")
    md_files = list(doc_out.glob("*.md"))
    html_files = list(doc_out.glob("*.html"))
    expect(bool(md_files) and bool(html_files), f"giftc doc missing .md/.html in {doc_out}")

    # 3. doctor
    doc_chk = run_cmd([str(giftc), "doctor"])
    expect(doc_chk.returncode == 0, f"giftc doctor failed: {doc_chk.stderr}")
    doc_env = parse_json_output(doc_chk.stdout, "doctor")
    expect(doc_env.get("ok") is True, f"doctor ok != true: {doc_env}")
    doc_data = doc_env.get("data", {})
    expect(doc_data.get("overall_healthy") is True, f"doctor overall_healthy != true: {doc_data}")
    expect(
        doc_data.get("passed_count") == doc_data.get("total_count"),
        f"doctor partial pass: {doc_data}",
    )

    # 4. verify (Wall 2 GFC1 v2 proof DAG)
    proof_file = sandbox / "valid.gfc1.json"
    proof_dag = {
        "magic": "GFC1v2",
        "premises": [
            {"Eq": [{"Var": "x"}, {"Var": "y"}]},
            {"Eq": [{"Var": "y"}, {"Var": "z"}]},
        ],
        "steps": [
            {"rule": {"Assume": 0}, "conclusion": {"Eq": [{"Var": "x"}, {"Var": "y"}]}},
            {"rule": {"Assume": 1}, "conclusion": {"Eq": [{"Var": "y"}, {"Var": "z"}]}},
            {"rule": {"Trans": [0, 1]}, "conclusion": {"Eq": [{"Var": "x"}, {"Var": "z"}]}},
        ],
        "target": {"Eq": [{"Var": "x"}, {"Var": "z"}]},
    }
    proof_file.write_text(json.dumps(proof_dag, indent=2), encoding="utf-8", newline="\n")
    ver_res = run_cmd([str(giftc), "verify", str(proof_file)])
    expect(ver_res.returncode == 0, f"giftc verify failed: {ver_res.stderr}")
    ver_env = parse_json_output(ver_res.stdout, "verify")
    expect(ver_env.get("ok") is True, f"verify ok != true: {ver_env}")
    expect(ver_env.get("data", {}).get("step_count") == 3, f"verify step_count != 3: {ver_env}")

    # 5. docs-sync --verify-ssot
    sync_res = run_cmd([str(giftc), "docs-sync", "--verify-ssot", str(REPO_ROOT)])
    expect(sync_res.returncode == 0, f"giftc docs-sync --verify-ssot failed: {sync_res.stderr}")
    sync_env = parse_json_output(sync_res.stdout, "docs-sync")
    expect(sync_env.get("ok") is True, f"docs-sync ok != true: {sync_env}")
    expect(
        sync_env.get("data", {}).get("sync_status") == "IN_SYNC",
        f"docs-sync status != IN_SYNC: {sync_env}",
    )

    return "fmt, doc, doctor (all healthy), verify (GFC1v2), docs-sync (IN_SYNC) passed"


def wf_10_showcase_apps(giftc: Path, sandbox: Path) -> str:
    """WF-10: All 4 showcase apps (`examples/showcase/01..04`) strictly verified end-to-end."""
    showcases = (
        ("01_logfmt_cli", Path("examples/showcase/01_logfmt_cli/src/main.gift"), False, True),
        ("02_ledger_api_service", Path("examples/showcase/02_ledger_api_service/src/main.gift"), True, True),
        ("03_wasm_form_validator", Path("examples/showcase/03_wasm_form_validator/src/lib.gift"), True, False),
        ("04_embedded_pid_controller", Path("examples/showcase/04_embedded_pid_controller/src/lib.gift"), False, False),
    )
    showcase_root = REPO_ROOT / "examples" / "showcase"
    discovered = sorted(d.name for d in showcase_root.iterdir() if d.is_dir())
    expected_labels = [label for label, _, _, _ in showcases]
    expect(
        discovered == expected_labels,
        f"WF-10 showcase directory drift: expected {expected_labels}, found {discovered}",
    )

    verified_count = 0
    for label, rel_entry, run_vm, has_native_binary in showcases:
        manifest = showcase_root / label / "gift.toml"
        expect(manifest.is_file(), f"{label}: missing showcase manifest {manifest}")
        entry = REPO_ROOT / rel_entry
        expect(entry.is_file(), f"missing showcase entry: {entry}")

        chk_res = run_cmd([str(giftc), "check", str(entry), "--json"])
        expect(chk_res.returncode == 0, f"{label}: check failed: {chk_res.stdout} {chk_res.stderr}")
        chk_json = parse_json_output(chk_res.stdout, f"showcase check {label}")
        expect(chk_json.get("ok") is True, f"{label}: check ok != true: {chk_json}")
        chk_diags = chk_json.get("diagnostics", [])
        expect(chk_diags == [], f"{label}: expected 0 check diagnostics, got {chk_diags}")

        out_dir = sandbox / f"showcase_{label}"
        bld_res = run_cmd([str(giftc), "build", str(entry), "--out", str(out_dir)])
        expect(bld_res.returncode == 0, f"{label}: build failed: {bld_res.stderr}")
        assert_no_forbidden_rust0_arith_patterns(out_dir, f"wf10_{label}")

        rc, _ = compile_and_maybe_run_rust0(
            out_dir,
            entry,
            sandbox,
            run_binary=has_native_binary,
            tag=f"wf10_{label}",
        )
        expect(rc == 0, f"{label}: compiled binary exited with {rc}")

        if run_vm:
            run_res = run_cmd([str(giftc), "run", str(entry)])
            expect(run_res.returncode == 0, f"{label}: giftc run failed: {run_res.stderr}")
        verified_count += 1

    expect(verified_count == 4, f"WF-10 expected 4 verified showcases, got {verified_count}")
    return "4/4 showcase apps (01_logfmt_cli..04_embedded_pid_controller) strictly verified and compiled"


def wf_11_fast_tier0_tests(_giftc: Path, _sandbox: Path) -> str:
    """WF-11: Fast test runner `scripts/test_fast.py --tier 0` passes cleanly."""
    test_script = REPO_ROOT / "scripts" / "test_fast.py"
    expect(test_script.is_file(), f"missing {test_script}")
    res = run_cmd(
        [sys.executable, "-B", str(test_script), "--tier", "0"],
        cwd=REPO_ROOT,
        timeout=CARGO_TIMEOUT_SECS,
    )
    expect(
        res.returncode == 0,
        f"test_fast.py --tier 0 failed (exit {res.returncode}):\n{res.stdout}\n{res.stderr}",
    )
    return "scripts/test_fast.py --tier 0 passed"


def wf_12_negative_fail_closed_sentinels(giftc: Path, sandbox: Path) -> str:
    """WF-12: Negative Fail-Closed sentinels verify exact error codes & non-zero exit."""
    sentinels = (
        ("type_mismatch", Path("tests/ui/fail/reject_type_mismatch.gift"), ("E-TYP-RET-MISMATCH",)),
        ("zone_a_purity", Path("tests/ui/fail/reject_zone_a_effect.gift"), ("E-EFF-CORE-M0-IMPURE",)),
        (
            "unauthorized_effect",
            Path("tests/ui/fail/reject_undeclared_effect.gift"),
            ("E-EFF-CAPABILITY-MISSING",),
        ),
        ("unbounded_loop", Path("tests/ui/fail/reject_unbounded_loop.gift"), ("E-W2-UNBOUNDED-LOOP",)),
        (
            "zone_a_recursive_adt",
            Path("tests/ui/fail/reject_zone_a_recursive_adt.gift"),
            ("E-ZON-RECURSIVE-ADT-ZONE-A", "E-ZONEA-RECURSIVE-ADT"),
        ),
    )
    capture_fixture = sandbox / "zone_a_capture.gift"
    capture_fixture.write_text(
        "fn capture() -> Int {\n  bind outer = 7\n"
        "  bind f = |x: Int| x + outer\n  f(1)\n}\n",
        encoding="utf-8", newline="\n",
    )
    sentinels = (*sentinels, ("zone_a_capture", capture_fixture, ("E-OWN-CAPTURE-ZONE-A",)))
    for label, rel_path, expected_codes in sentinels:
        fixture = REPO_ROOT / rel_path
        expect(fixture.is_file(), f"missing negative sentinel: {fixture}")

        res = run_cmd([str(giftc), "check", str(fixture), "--json"])
        expect(
            res.returncode != 0,
            f"sentinel `{label}` ({rel_path}) unexpectedly exited 0: {res.stdout}",
        )
        report = parse_json_output(res.stdout, f"sentinel {label}")
        if report.get("schema") == "gift.cli.envelope.v1":
            report = report.get("data")
            expect(isinstance(report, dict), f"{label}: check report must be an object")
        diagnostics = report.get("diagnostics", [])
        expect(isinstance(diagnostics, list), f"{label}: diagnostics must be an array")
        actual_codes = {entry.get("code") for entry in diagnostics if isinstance(entry, dict)}
        annotations = re.findall(r"//~\s+ERROR\s+(E-[A-Z0-9-]+)", fixture.read_text(encoding="utf-8"))
        required_codes = set(annotations) if annotations else set(expected_codes)
        expect(
            required_codes <= actual_codes,
            f"sentinel `{label}` expected {sorted(required_codes)}, got {sorted(str(c) for c in actual_codes)}",
        )
        matched = [entry for entry in diagnostics if entry.get("code") in required_codes]
        expect(
            len(matched) >= 1,
            f"sentinel `{label}` matched 0 diagnostics for required codes {sorted(required_codes)}",
        )
        for entry in matched:
            span = entry.get("span")
            expect(
                isinstance(span, dict),
                f"sentinel `{label}` diagnostic `{entry.get('code')}` missing structured `span`: {entry}",
            )
            assert isinstance(span, dict)
            file_id = span.get("file_id")
            line = span.get("line")
            col = span.get("col")
            expect(
                (isinstance(file_id, str) and bool(file_id)) or (isinstance(file_id, int) and file_id >= 0),
                f"sentinel `{label}` diagnostic `{entry.get('code')}` has invalid span.file_id: {span}",
            )
            expect(
                isinstance(line, int) and line >= 1,
                f"sentinel `{label}` diagnostic `{entry.get('code')}` has invalid span.line: {span}",
            )
            expect(
                isinstance(col, int) and col >= 1,
                f"sentinel `{label}` diagnostic `{entry.get('code')}` has invalid span.col: {span}",
            )

    expect(len(sentinels) == 6, f"WF-12 expected 6 negative sentinels, got {len(sentinels)}")
    expect(not PENDING_ACTIONS, f"WF-12 must have empty pending_actions, got: {PENDING_ACTIONS}")

    # Verify canonical GFTSPAN2 wire magic emitted in workspace build `target/gift_spans.bin`.
    span_ws = sandbox / "gftspan2_ws"
    (span_ws / "src").mkdir(parents=True, exist_ok=True)
    (span_ws / "gift.toml").write_text(
        '[package]
name = "gftspan2_probe"
version = "0.1.0"
edition = "2024"
entry = "src/main.gift"
',
        encoding="utf-8",
        newline="
",
    )
    (span_ws / "src" / "main.gift").write_text(
        "fn main() -> Int {
  42
}
",
        encoding="utf-8",
        newline="
",
    )
    span_out = sandbox / "gftspan2_out"
    ws_bld = run_cmd(
        [str(giftc), "build", "--workspace", str(span_ws / "gift.toml"), "--out", str(span_out)]
    )
    expect(
        ws_bld.returncode == 0,
        f"WF-12 GFTSPAN2 workspace build failed (exit {ws_bld.returncode}): {ws_bld.stderr}",
    )
    span_bin = span_out / "target" / "gift_spans.bin"
    expect(span_bin.is_file(), f"WF-12 missing emitted span table: {span_bin}")
    span_raw = span_bin.read_bytes()
    expect(
        span_raw.startswith(b"GFTSPAN2"),
        f"WF-12 expected GFTSPAN2 magic header in {span_bin}, got {span_raw[:8]!r}",
    )

    return (
        f"{len(sentinels)}/{len(sentinels)} negative fail-closed sentinels rejected with exact codes & "
        "structured spans (file_id/line/col), 0 pending_actions, and GFTSPAN2 magic verified"
    )


WORKFLOWS: tuple[WorkflowSpec, ...] = (
    WorkflowSpec("WF-01", "2-tier CLI help", wf_01_cli_help),
    WorkflowSpec("WF-02", "5 templates init/check/build/rustc/run", wf_02_templates_init_build_rustc),
    WorkflowSpec("WF-03", "eject-workspace 3-Zone cargo check", wf_03_eject_workspace_cargo_check),
    WorkflowSpec("WF-04", "giftc run capability sandbox", wf_04_run_capability_sandbox),
    WorkflowSpec("WF-05", "giftc watch --once --json", wf_05_watch_once_json),
    WorkflowSpec("WF-06", "giftc repl & exit codes 0/1/2/3", wf_06_repl_and_exit_codes),
    WorkflowSpec("WF-07", "DAP 1.68 Content-Length stdio framing", wf_07_dap_stdio_framing),
    WorkflowSpec("WF-08", "LSP 3.17 Content-Length stdio framing", wf_08_lsp_stdio_framing),
    WorkflowSpec("WF-09", "fmt/doc/doctor/verify/docs-sync", wf_09_maintenance_commands),
    WorkflowSpec("WF-10", "4 showcase apps check/build/rustc/run", wf_10_showcase_apps),
    WorkflowSpec("WF-11", "test_fast.py --tier 0", wf_11_fast_tier0_tests),
    WorkflowSpec("WF-12", "negative fail-closed sentinels", wf_12_negative_fail_closed_sentinels),
)


def execute_workflows(
    giftc: Path,
    selected_ids: set[str] | None,
) -> tuple[list[WorkflowResult], int]:
    """Run selected workflows in isolated temporary sandboxes."""
    t_wall0 = time.perf_counter()
    results: list[WorkflowResult] = []
    for spec in WORKFLOWS:
        if selected_ids is not None and spec.id not in selected_ids:
            continue
        t0 = time.perf_counter()
        ACTIVE_COMMANDS.clear()
        PENDING_ACTIONS.clear()
        try:
            with tempfile.TemporaryDirectory(prefix=f"gift_{spec.id.lower()}_") as tmp_dir:
                detail = spec.runner(giftc, Path(tmp_dir))
            passed = not PENDING_ACTIONS
            if PENDING_ACTIONS:
                detail += "; pending: " + "; ".join(PENDING_ACTIONS)
        except Exception as exc:
            detail = str(exc)
            passed = False
        elapsed_ms = int(round((time.perf_counter() - t0) * 1000))
        results.append(
            WorkflowResult(
                id=spec.id,
                title=spec.title,
                passed=passed,
                elapsed_ms=elapsed_ms,
                detail=detail,
                commands=list(ACTIVE_COMMANDS),
                pending_actions=list(PENDING_ACTIONS),
            )
        )
        status = "PASS" if passed else "FAIL"
        print(
            f"[{spec.id}] {status} ({elapsed_ms} ms): {spec.title}",
            file=sys.stderr,
            flush=True,
        )
    wall_ms = int(round((time.perf_counter() - t_wall0) * 1000))
    return results, wall_ms


def print_summary(
    results: Sequence[WorkflowResult],
    wall_ms: int,
    *,
    verbose: bool,
    stream: Any,
) -> None:
    """Render a deterministic summary table for executed workflows."""
    id_w = max((len(r.id) for r in results), default=5)
    title_w = max((len(r.title) for r in results), default=10)
    hdr = f"  {'ID':<{id_w}}  {'Workflow':<{title_w}}  {'Status':<6}  {'Elapsed':>8}"
    rule = "  " + "-" * (len(hdr) - 2)
    print("\nGift 12-Workflow Live E2E Acceptance Matrix", file=stream)
    print(rule, file=stream)
    print(hdr, file=stream)
    print(rule, file=stream)
    for res in results:
        status = "PASS" if res.passed else "FAIL"
        print(
            f"  {res.id:<{id_w}}  {res.title:<{title_w}}  {status:<6}  {res.elapsed_ms:>6} ms",
            file=stream,
        )
    print(rule, file=stream)
    passed = sum(1 for r in results if r.passed)
    total = len(results)
    verdict = "PASS" if passed == total else "FAIL"
    print(f"  TOTAL: {passed}/{total} {verdict} (wall {wall_ms} ms)\n", file=stream)
    for res in results:
        if not res.passed or verbose:
            tag = "PASS" if res.passed else "FAIL"
            print(f"=== {res.id}: {res.title} [{tag}] ===", file=stream)
            print(res.detail, file=stream)
            print(file=stream)


def parse_args(argv: Sequence[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run the 12-workflow live E2E acceptance matrix (WF-01..WF-12).",
    )
    parser.add_argument(
        "--giftc",
        type=str,
        default=None,
        help="Explicit prebuilt giftc binary; by default build the current workspace binary with Cargo.",
    )
    parser.add_argument(
        "--json-report",
        nargs="?",
        const="-",
        default=None,
        metavar="PATH",
        help="Emit structured JSON report to PATH (or stdout if no path / '-' is given).",
    )
    parser.add_argument(
        "--workflow",
        action="append",
        default=None,
        help="Run only specific workflow ID(s) (e.g. --workflow WF-01). Defaults to all 12 workflows.",
    )
    parser.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Print detail lines for passing workflows as well as failures.",
    )
    return parser.parse_args(argv)


def source_identity() -> dict[str, Any]:
    """Hash the exact tracked and nonignored input tree, including dirty contents."""
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=REPO_ROOT, capture_output=True, check=True, timeout=DEFAULT_TIMEOUT_SECS,
    )
    paths = sorted(set(path for path in listed.stdout.split(b"\0") if path))
    digest = hashlib.sha256(b"GIFT:WORKTREE:V1\0")
    for raw in paths:
        path = REPO_ROOT / os.fsdecode(raw)
        digest.update(len(raw).to_bytes(8, "little"))
        digest.update(raw)
        if path.is_symlink():
            contents = os.fsencode(os.readlink(path))
            digest.update(b"symlink\0")
        elif path.is_file():
            contents = path.read_bytes()
            digest.update(b"file\0")
        elif path.exists():
            raise WorkflowAssertionError(f"unsupported source input kind: {path}")
        else:
            contents = b""
            digest.update(b"deleted\0")
        digest.update(len(contents).to_bytes(8, "little"))
        digest.update(contents)
    return {"algorithm": "sha256", "tree_sha256": digest.hexdigest(), "path_count": len(paths)}


def evidence_identity(giftc: Path) -> dict[str, Any]:
    """Bind results to their binary, source tree, lockfile, tools, and build flags."""
    tools = {}
    for executable in ("rustc", "cargo"):
        probe = run_cmd([executable, "--version"])
        expect(probe.returncode == 0, f"cannot identify {executable}: {probe.stderr}")
        tools[executable] = probe.stdout.strip()
    flags = {key: os.environ.get(key, "") for key in (
        "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET", "CARGO_TARGET_DIR",
        "CARGO_BUILD_JOBS", "RUST_TEST_THREADS", "CARGO_OFFLINE",
    )}
    return {
        "source": source_identity(),
        "giftc_sha256": hashlib.sha256(giftc.read_bytes()).hexdigest(),
        "cargo_lock_sha256": hashlib.sha256((REPO_ROOT / "Cargo.lock").read_bytes()).hexdigest(),
        "toolchains": tools,
        "environment": flags,
        "python": sys.version,
    }


def main(argv: Sequence[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    selected_ids = set(args.workflow) if args.workflow else None
    if selected_ids is not None:
        known = {w.id for w in WORKFLOWS}
        unknown = sorted(selected_ids - known)
        if unknown:
            print(f"error: unknown workflow ID(s): {', '.join(unknown)}", file=sys.stderr)
            return 2

    try:
        giftc_path = resolve_giftc_binary(args.giftc)
        identity = evidence_identity(giftc_path)
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    results, wall_ms = execute_workflows(giftc_path, selected_ids)
    source_unchanged = identity["source"] == source_identity()
    binary_unchanged = identity["giftc_sha256"] == hashlib.sha256(giftc_path.read_bytes()).hexdigest()
    all_passed = all(r.passed for r in results) and source_unchanged and binary_unchanged
    if not source_unchanged or not binary_unchanged:
        print("Evidence invalidated: source tree or giftc changed during verification", file=sys.stderr)

    report_payload = {
        "schema": "gift.e2e.workflows.v2",
        "giftc": str(giftc_path),
        "all_passed": all_passed,
        "evidence": identity,
        "source_unchanged": source_unchanged,
        "binary_unchanged": binary_unchanged,
        "full_matrix_selected": selected_ids is None or selected_ids == {w.id for w in WORKFLOWS},
        "passed_count": sum(1 for r in results if r.passed),
        "total_count": len(results),
        "wall_ms": wall_ms,
        "workflows": [asdict(r) for r in results],
    }

    if args.json_report == "-":
        print_summary(results, wall_ms, verbose=args.verbose, stream=sys.stderr)
        print(json.dumps(report_payload, indent=2))
    else:
        print_summary(results, wall_ms, verbose=args.verbose, stream=sys.stdout)
        if args.json_report:
            report_path = Path(args.json_report)
            report_path.parent.mkdir(parents=True, exist_ok=True)
            report_path.write_text(
                json.dumps(report_payload, indent=2) + "\n",
                encoding="utf-8",
                newline="\n",
            )

    return 0 if all_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
