#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Stage-0 Determinism & 4-Target Execution Parity Verification Pipeline (`ADR-078` Reference Suite).

Architectural Scope (`ADR-078`):
  Per `docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md`, Rust `giftc` is
  Gift's permanent production compiler and Stage-1/2/3 self-hosting is an explicit Non-Goal.
  `compiler/**/*.gift` serves as the permanent **Language Expressiveness, Stage-0 Determinism
  & 4-Target Execution Parity Reference Suite** — verifying `giftc check` across all 10
  compiler-domain `.gift` modules, bit-exact Stage-0 Pass 1 == Pass 2 SHA-256 reproducibility,
  independent Wall-2 `GFC3-v1` verification, and identical 4-target live execution parity.

Verifies:
  1. All 10 `compiler/**/*.gift` modules (9 Zone A/B/C modules + `compiler/bootstrap_driver.gift`)
     pass `giftc check` with 0 errors.
  2. Stage-0 Pass 1 compilation of `compiler/bootstrap_driver.gift` to:
       - Native Linux x86-64 `elf64` (0-rustc) and host `pe64` on Windows
       - `wasm` (Wasm32 1.0)
       - `rust0` (ejected Rust-0 compiled with `rustc --edition 2024 -C opt-level=3 -D warnings`)
       - Wall 2 `gfc3` proof certificate verified by `gift-verifier`
  3. Live 4-target execution parity across:
       - Native host binary (`elf64` or `pe64`)
       - `rust0` native binary
       - `wasm` via Node.js (`WebAssembly.instantiate`)
       - Reference `giftc run` (UpqVm)
     Asserts 100% identical non-zero deterministic verdict across all 4 targets.
  4. Stage-0 clean Pass 2 determinism:
     Re-compiles `compiler/bootstrap_driver.gift` with the same Stage-0 `giftc` in a clean
     directory and asserts bit-exact SHA-256 identity between Pass 1 and Pass 2 for
     `elf64`, `wasm`, `gfc3`, and `rust0`.
  5. Stage-0 `gift-ops ddc` repeat-determinism & verdict parity check (Stage-1/2/3
     self-hosting is formally superseded as a Non-Goal by `ADR-078`).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple


def resolve_node_bin() -> str:
    found = shutil.which("node")
    if found:
        return found
    if Path("/usr/bin/node").is_file():
        return "/usr/bin/node"
    raise RuntimeError("Could not locate Node.js executable (`node`) on PATH or at /usr/bin/node")


def exe_name(stem: str) -> str:
    return f"{stem}.exe" if os.name == "nt" else stem


def native_host_target() -> str:
    return "pe64" if os.name == "nt" else "elf64"

RUST0_RUNNER_SRC = """\
fn main() {
    match bootstrap_driver::main_entry() {
        Ok(val) => {
            println!("{val}");
            std::process::exit((val & 0xFF) as i32);
        }
        Err(err) => {
            eprintln!("bootstrap_driver error: {err}");
            std::process::exit(1);
        }
    }
}
"""

WASM_RUNNER_JS = """\
const fs = require("fs");
const wasmPath = process.argv[1];
const bytes = fs.readFileSync(wasmPath);
WebAssembly.instantiate(bytes, { env: { print_i64: () => {} } })
  .then(({ instance }) => {
    if (typeof instance.exports.main !== "function") {
      console.error("wasm module missing exported main()");
      process.exit(2);
    }
    const res = instance.exports.main();
    process.stdout.write(res.toString() + "\\n");
  })
  .catch((err) => {
    console.error("wasm instantiation error:", err);
    process.exit(1);
  });
"""


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def run_cmd(
    cmd: List[str],
    *,
    cwd: Path,
    env: Optional[Dict[str, str]] = None,
    check: bool = True,
) -> subprocess.CompletedProcess[str]:
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        env=env,
        text=True,
        capture_output=True,
    )
    if check and proc.returncode != 0:
        raise RuntimeError(
            f"Command failed (exit={proc.returncode}): {' '.join(cmd)}\n"
            f"stdout:\n{proc.stdout}\nstderr:\n{proc.stderr}"
        )
    return proc


def resolve_or_build_binaries(
    repo_root: Path,
    giftc_arg: Optional[str],
    verifier_arg: Optional[str],
    ops_arg: Optional[str],
    target_dir: Path,
) -> Tuple[Path, Path, Path]:
    giftc = Path(giftc_arg) if giftc_arg else None
    verifier = Path(verifier_arg) if verifier_arg else None
    gift_ops = Path(ops_arg) if ops_arg else None

    if giftc is None:
        for profile in ("debug", "release"):
            cand = target_dir / profile / exe_name("giftc")
            if cand.is_file() and os.access(cand, os.X_OK):
                giftc = cand
                break

    if verifier is None:
        for profile in ("debug", "release"):
            cand = target_dir / profile / exe_name("gift-verifier")
            if cand.is_file() and os.access(cand, os.X_OK):
                verifier = cand
                break

    if gift_ops is None:
        for profile in ("debug", "release"):
            cand = target_dir / profile / exe_name("gift-ops")
            if cand.is_file() and os.access(cand, os.X_OK):
                gift_ops = cand
                break

    need_build = (
        giftc is None
        or not giftc.is_file()
        or verifier is None
        or not verifier.is_file()
        or gift_ops is None
        or not gift_ops.is_file()
    )
    if need_build:
        env = os.environ.copy()
        env["CARGO_BUILD_JOBS"] = "1"
        env["CARGO_TARGET_DIR"] = str(target_dir)
        run_cmd(
            ["cargo", "build", "--bin", "giftc", "--bin", "gift-verifier", "--bin", "gift-ops"],
            cwd=repo_root,
            env=env,
            check=True,
        )
        if giftc is None:
            giftc = target_dir / "debug" / exe_name("giftc")
        if verifier is None:
            verifier = target_dir / "debug" / exe_name("gift-verifier")
        if gift_ops is None:
            gift_ops = target_dir / "debug" / exe_name("gift-ops")

    assert giftc is not None and giftc.is_file(), f"giftc not found: {giftc}"
    assert verifier is not None and verifier.is_file(), f"gift-verifier not found: {verifier}"
    assert gift_ops is not None and gift_ops.is_file(), f"gift-ops not found: {gift_ops}"
    return giftc.resolve(), verifier.resolve(), gift_ops.resolve()


def collect_compiler_gift_files(repo_root: Path) -> List[Path]:
    compiler_dir = repo_root / "compiler"
    files = sorted(compiler_dir.rglob("*.gift"))
    if len(files) != 10:
        raise RuntimeError(
            f"Expected exactly 10 compiler/**/*.gift files, found {len(files)}: "
            + ", ".join(str(p.relative_to(repo_root)) for p in files)
        )
    return files


def compile_pass(
    *,
    repo_root: Path,
    giftc: Path,
    verifier: Path,
    driver_src: Path,
    pass_dir: Path,
    compile_rust0_bin: bool,
) -> Dict[str, object]:
    if pass_dir.exists():
        shutil.rmtree(pass_dir)
    pass_dir.mkdir(parents=True, exist_ok=True)

    elf_path = pass_dir / "bootstrap_driver.elf64"
    native_path = pass_dir / ("bootstrap_driver.exe" if native_host_target() == "pe64" else "bootstrap_driver.elf64")
    wasm_path = pass_dir / "bootstrap_driver.wasm"
    rust0_rs_path = pass_dir / "bootstrap_driver.rs"
    gfc3_path = pass_dir / "bootstrap_driver.gfc3"

    # 1. Wall 2 GFC3 verification + certificate emission
    chk = run_cmd(
        [
            str(giftc),
            "check",
            "--verify",
            "--emit-gfc3",
            str(gfc3_path),
            str(driver_src),
        ],
        cwd=repo_root,
    )
    ver = run_cmd(
        [
            str(verifier),
            "--verify-gfc3",
            str(gfc3_path),
            "--artifact",
            str(driver_src),
        ],
        cwd=repo_root,
    )
    if "ACCEPTED" not in ver.stdout:
        raise RuntimeError(f"gift-verifier did not report ACCEPTED: {ver.stdout}")

    # 2. Native ELF64 (+ host PE64 on Windows)
    run_cmd(
        [str(giftc), "build", str(driver_src), "--target", "elf64", "-o", str(elf_path)],
        cwd=repo_root,
    )
    os.chmod(elf_path, 0o755)
    if native_path != elf_path:
        run_cmd(
            [str(giftc), "build", str(driver_src), "--target", native_host_target(), "-o", str(native_path)],
            cwd=repo_root,
        )

    # 3. Wasm32
    run_cmd(
        [str(giftc), "build", str(driver_src), "--target", "wasm", "-o", str(wasm_path)],
        cwd=repo_root,
    )

    # 4. Rust-0
    run_cmd(
        [str(giftc), "build", str(driver_src), "--target", "rust0", "-o", str(rust0_rs_path)],
        cwd=repo_root,
    )

    rust0_bin_path: Optional[Path] = None
    if compile_rust0_bin:
        rlib_path = pass_dir / "libbootstrap_driver.rlib"
        runner_rs_path = pass_dir / "runner.rs"
        rust0_bin_path = pass_dir / exe_name("bootstrap_driver_rust0")
        runner_rs_path.write_text(RUST0_RUNNER_SRC, encoding="utf-8")

        run_cmd(
            [
                "rustc",
                "--edition",
                "2024",
                "--crate-type",
                "lib",
                "--crate-name",
                "bootstrap_driver",
                "-C",
                "opt-level=3",
                "-D",
                "warnings",
                str(rust0_rs_path),
                "-o",
                str(rlib_path),
            ],
            cwd=repo_root,
        )
        run_cmd(
            [
                "rustc",
                "--edition",
                "2024",
                "-C",
                "opt-level=3",
                "-D",
                "warnings",
                "--extern",
                f"bootstrap_driver={rlib_path}",
                str(runner_rs_path),
                "-o",
                str(rust0_bin_path),
            ],
            cwd=repo_root,
        )
        os.chmod(rust0_bin_path, 0o755)

    return {
        "elf64_path": str(elf_path),
        "native_path": str(native_path),
        "wasm_path": str(wasm_path),
        "rust0_rs_path": str(rust0_rs_path),
        "rust0_bin_path": str(rust0_bin_path) if rust0_bin_path else None,
        "gfc3_path": str(gfc3_path),
        "sha256": {
            "elf64": sha256_file(elf_path),
            native_host_target(): sha256_file(native_path),
            "wasm": sha256_file(wasm_path),
            "gfc3": sha256_file(gfc3_path),
            "rust0": sha256_file(rust0_rs_path),
        },
        "bytes": {
            "elf64": elf_path.stat().st_size,
            native_host_target(): native_path.stat().st_size,
            "wasm": wasm_path.stat().st_size,
            "gfc3": gfc3_path.stat().st_size,
            "rust0": rust0_rs_path.stat().st_size,
        },
        "giftc_verify_stdout": chk.stdout.strip(),
        "verifier_stdout": ver.stdout.strip(),
    }


def execute_targets(
    *,
    repo_root: Path,
    giftc: Path,
    driver_src: Path,
    native_path: Path,
    wasm_path: Path,
    rust0_bin_path: Path,
) -> Dict[str, int]:
    node_bin = resolve_node_bin()
    # 1. Host native binary (PE64 on Windows, ELF64 on Linux)
    native_proc = run_cmd([str(native_path)], cwd=repo_root, check=False)
    native_exit = native_proc.returncode

    # 2. Rust-0 native binary
    rust0_proc = run_cmd([str(rust0_bin_path)], cwd=repo_root, check=False)
    rust0_stdout_val = int(rust0_proc.stdout.strip())
    rust0_exit = rust0_proc.returncode
    if rust0_stdout_val != rust0_exit:
        raise RuntimeError(
            f"Rust-0 stdout ({rust0_stdout_val}) != exit code ({rust0_exit})"
        )

    # 3. Wasm32 via Node.js WebAssembly.instantiate
    wasm_proc = run_cmd(
        [node_bin, "-e", WASM_RUNNER_JS, str(wasm_path)],
        cwd=repo_root,
        check=True,
    )
    wasm_val = int(wasm_proc.stdout.strip())

    # 4. Reference UpqVm via `giftc run`
    vm_proc = run_cmd([str(giftc), "run", str(driver_src)], cwd=repo_root, check=True)
    m = re.search(r"exit=(-?\d+)", vm_proc.stdout)
    if not m:
        raise RuntimeError(f"Could not parse UpqVm exit value from: {vm_proc.stdout}")
    vm_val = int(m.group(1))

    return {
        native_host_target(): native_exit,
        "rust0": rust0_exit,
        "wasm": wasm_val,
        "upqvm": vm_val,
    }


def main() -> int:
    repo_root = Path(__file__).resolve().parent.parent
    default_target_dir = os.environ.get("CARGO_TARGET_DIR") or str(repo_root / "target")
    parser = argparse.ArgumentParser(
        description=(
            "Stage-0 determinism and 4-target execution parity verification for Gift's "
            "compiler fixture (true Stage-1/2/3 self-hosting remains OPEN under GAP-V3-02)."
        )
    )
    parser.add_argument("--giftc", default=None, help="Path to giftc binary")
    parser.add_argument("--verifier", default=None, help="Path to gift-verifier binary")
    parser.add_argument("--ops", default=None, help="Path to gift-ops binary")
    parser.add_argument(
        "--target-dir",
        default=default_target_dir,
        help="Cargo target directory (default: $CARGO_TARGET_DIR or <repo>/target)",
    )
    parser.add_argument(
        "--work-dir",
        default=None,
        help="Executable scratch directory for Stage-0 Pass 1 / Pass 2 outputs",
    )
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    target_dir = Path(args.target_dir)
    work_dir = Path(args.work_dir) if args.work_dir else (target_dir / "bootstrap_verify")
    driver_src = repo_root / "compiler" / "bootstrap_driver.gift"

    giftc, verifier, gift_ops = resolve_or_build_binaries(
        repo_root, args.giftc, args.verifier, args.ops, target_dir
    )

    # Step 1: giftc check on all 10 compiler/**/*.gift files
    gift_files = collect_compiler_gift_files(repo_root)
    check_results: List[Dict[str, object]] = []
    for gf in gift_files:
        rel = gf.relative_to(repo_root).as_posix()
        proc = run_cmd([str(giftc), "check", str(gf)], cwd=repo_root, check=True)
        check_results.append(
            {
                "file": rel,
                "exit_code": proc.returncode,
                "summary": proc.stdout.strip(),
            }
        )

    # Step 2: Stage-0 Pass 1 compilation + Wall 2 GFC3 verification
    pass1 = compile_pass(
        repo_root=repo_root,
        giftc=giftc,
        verifier=verifier,
        driver_src=driver_src,
        pass_dir=work_dir / "pass1",
        compile_rust0_bin=True,
    )

    # Step 3: Stage-0 live 4-target execution parity across native host binary, rust0, wasm, and UpqVm
    stage0_exec = execute_targets(
        repo_root=repo_root,
        giftc=giftc,
        driver_src=driver_src,
        native_path=Path(str(pass1["native_path"])),
        wasm_path=Path(str(pass1["wasm_path"])),
        rust0_bin_path=Path(str(pass1["rust0_bin_path"])),
    )

    verdict_values = set(stage0_exec.values())
    if len(verdict_values) != 1:
        raise RuntimeError(f"Stage-0 4-target execution parity mismatch: {stage0_exec}")
    verdict = next(iter(verdict_values))
    if verdict <= 0 or verdict > 255:
        raise RuntimeError(f"Expected non-zero exit byte in 1..=255, got {verdict}")

    # Step 4: Stage-0 clean Pass 2 determinism + bit-exact SHA-256 comparison (Pass 1 == Pass 2)
    pass2 = compile_pass(
        repo_root=repo_root,
        giftc=giftc,
        verifier=verifier,
        driver_src=driver_src,
        pass_dir=work_dir / "pass2",
        compile_rust0_bin=False,
    )

    p1_sha: Dict[str, str] = pass1["sha256"]  # type: ignore[assignment]
    p2_sha: Dict[str, str] = pass2["sha256"]  # type: ignore[assignment]
    repro_parity: Dict[str, bool] = {}
    artifacts = ("elf64", "wasm", "gfc3", "rust0") if native_host_target() == "elf64" else ("elf64", "pe64", "wasm", "gfc3", "rust0")
    for artifact in artifacts:
        matched = p1_sha[artifact] == p2_sha[artifact]
        repro_parity[artifact] = matched
        if not matched:
            raise RuntimeError(
                f"Stage-0 Pass 1 vs Pass 2 SHA-256 mismatch for {artifact}:\n"
                f"  Pass 1: {p1_sha[artifact]}\n"
                f"  Pass 2: {p2_sha[artifact]}"
            )

    # Also live-verify Pass 2 native binary and Wasm execution matches Pass 1 verdict
    node_bin = resolve_node_bin()
    p2_native_exit = run_cmd([str(pass2["native_path"])], cwd=repo_root, check=False).returncode
    p2_wasm_val = int(
        run_cmd(
            [node_bin, "-e", WASM_RUNNER_JS, str(pass2["wasm_path"])],
            cwd=repo_root,
            check=True,
        ).stdout.strip()
    )
    if p2_native_exit != verdict or p2_wasm_val != verdict:
        raise RuntimeError(
            f"Stage-0 Pass 2 execution mismatch: {native_host_target()}={p2_native_exit}, wasm={p2_wasm_val}, expected={verdict}"
        )

    # Step 5: Stage-0 `gift-ops ddc` repeat-determinism harness check (Stage-1/2/3 self-hosting Non-Goal: ADR-078)
    ddc_proc = run_cmd([str(gift_ops), "ddc"], cwd=repo_root, check=True)
    if "BIT_EXACT_AGREEMENT" not in ddc_proc.stdout:
        raise RuntimeError(f"gift-ops ddc harness check failed:\n{ddc_proc.stdout}")
    m_vm = re.search(r"vm_exit:\s*(\d+)", ddc_proc.stdout)
    if not m_vm or int(m_vm.group(1)) != verdict:
        raise RuntimeError(f"gift-ops ddc vm_exit mismatch vs Stage-0 verdict {verdict}: {ddc_proc.stdout}")

    report = {
        "status": "PASS",
        "verification_scope": "adr076_reference_suite_stage0_determinism_and_4target_parity",
        "self_hosting_non_goal_adr": "ADR-078",
        "giftc": str(giftc),
        "verifier": str(verifier),
        "gift_ops": str(gift_ops),
        "compiler_files_checked": len(check_results),
        "check_results": check_results,
        "stage0_verdict": verdict,
        "stage0_pass1_execution": stage0_exec,
        "stage0_pass2_execution": {native_host_target(): p2_native_exit, "wasm": p2_wasm_val},
        "pass1_sha256": p1_sha,
        "pass2_sha256": p2_sha,
        "artifact_bytes": pass1["bytes"],
        "stage0_pass1_pass2_bit_exact": repro_parity,
        "gift_ops_ddc_smoke_passed": True,
        "gfc3_verifier": pass1["verifier_stdout"],
    }

    if args.json:
        print(json.dumps(report, indent=2))
        return 0

    print("=== Gift Reference Suite Verification (ADR-078: Stage-0 Determinism & 4-Target Parity) ===")
    print("Note     : Per ADR-078, Rust `giftc` is the permanent production compiler (self-hosting is a Non-Goal).")
    print("           Verifies compiler/*.gift expressiveness, Stage-0 determinism, Wall-2 GFC3, and 4-target parity.")
    print(f"giftc    : {giftc}")
    print(f"verifier : {verifier}")
    print(f"gift-ops : {gift_ops}")
    print(f"\n[1/5] Frontend Check ({len(check_results)}/10 compiler/**/*.gift files):")
    for item in check_results:
        print(f"  PASS (exit={item['exit_code']}) {item['file']}")
    print(f"\n[2/5] Wall 2 GFC3 Verification:")
    print(f"  {pass1['giftc_verify_stdout']}")
    print(f"  {pass1['verifier_stdout']}")
    print(f"\n[3/5] Stage-0 Live 4-Target Execution Parity (verdict={verdict}):")
    for target, code in stage0_exec.items():
        print(f"  {target:<6} : exit/result = {code}")
    print(f"  Parity : 100% IDENTICAL across {native_host_target()}, rust0, wasm, and UpqVm")
    print(f"\n[4/5] Stage-0 Deterministic Reproducibility (Pass 1 vs Pass 2 SHA-256):")
    p1_bytes: Dict[str, int] = pass1["bytes"]  # type: ignore[assignment]
    for artifact in artifacts:
        print(
            f"  {artifact:<6} ({p1_bytes[artifact]:>5} bytes) : {p1_sha[artifact]} [BIT-EXACT]"
        )
    print(f"  Pass 2 live exec  : {native_host_target()}={p2_native_exit}, wasm={p2_wasm_val} [MATCH]")
    print(f"\n[5/5] Stage-0 `gift-ops ddc` Determinism Check (Self-Hosting Non-Goal: ADR-078):")
    for line in ddc_proc.stdout.strip().splitlines():
        print(f"  {line}")
    print("\nADR-078 REFERENCE SUITE (STAGE-0 DETERMINISM & 4-TARGET PARITY): 100% PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
