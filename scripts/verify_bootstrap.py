#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Stage-1 / Stage-2 Self-Hosting Bootstrap Verification Pipeline for Gift's 3-Zone Compiler.

Verifies:
  1. All 10 `compiler/**/*.gift` modules (9 Zone A/B/C modules + `compiler/bootstrap_driver.gift`)
     pass `giftc check` with 0 errors.
  2. Stage-1 compilation of `compiler/bootstrap_driver.gift` to:
       - Native Linux x86-64 `elf64` (0-rustc)
       - `wasm` (Wasm32 1.0)
       - `rust0` (ejected Rust-0 compiled with `rustc --edition 2024 -C opt-level=3 -D warnings`)
       - Wall 2 `gfc3` proof certificate verified by `gift-verifier`
  3. Live cross-target execution parity across:
       - Stage-1 native `elf64`
       - Stage-1 `rust0` native binary
       - Stage-1 `wasm` via `/usr/bin/node` (`WebAssembly.instantiate`)
       - Reference `giftc run` (UpqVm)
     Asserts 100% identical non-zero deterministic verdict across all targets.
  4. Stage-2 clean Pass 2 reproducibility:
     Re-compiles `compiler/bootstrap_driver.gift` in a clean directory and asserts
     bit-exact SHA-256 identity between Pass 1 and Pass 2 for `elf64`, `wasm`, `gfc3`, and `rust0`.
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


NODE_BIN = "/usr/bin/node"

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
    target_dir: Path,
) -> Tuple[Path, Path]:
    giftc = Path(giftc_arg) if giftc_arg else None
    verifier = Path(verifier_arg) if verifier_arg else None

    if giftc is None:
        for profile in ("debug", "release"):
            cand = target_dir / profile / "giftc"
            if cand.is_file() and os.access(cand, os.X_OK):
                giftc = cand
                break

    if verifier is None:
        for profile in ("debug", "release"):
            cand = target_dir / profile / "gift-verifier"
            if cand.is_file() and os.access(cand, os.X_OK):
                verifier = cand
                break

    need_build = (
        giftc is None
        or not giftc.is_file()
        or verifier is None
        or not verifier.is_file()
    )
    if need_build:
        env = os.environ.copy()
        env["CARGO_BUILD_JOBS"] = "1"
        env["CARGO_TARGET_DIR"] = str(target_dir)
        run_cmd(
            ["cargo", "build", "--bin", "giftc", "--bin", "gift-verifier"],
            cwd=repo_root,
            env=env,
            check=True,
        )
        if giftc is None:
            giftc = target_dir / "debug" / "giftc"
        if verifier is None:
            verifier = target_dir / "debug" / "gift-verifier"

    assert giftc is not None and giftc.is_file(), f"giftc not found: {giftc}"
    assert verifier is not None and verifier.is_file(), f"gift-verifier not found: {verifier}"
    return giftc.resolve(), verifier.resolve()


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

    # 2. Native ELF64
    run_cmd(
        [str(giftc), "build", str(driver_src), "--target", "elf64", "-o", str(elf_path)],
        cwd=repo_root,
    )
    os.chmod(elf_path, 0o755)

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
        rust0_bin_path = pass_dir / "bootstrap_driver_rust0"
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
        "wasm_path": str(wasm_path),
        "rust0_rs_path": str(rust0_rs_path),
        "rust0_bin_path": str(rust0_bin_path) if rust0_bin_path else None,
        "gfc3_path": str(gfc3_path),
        "sha256": {
            "elf64": sha256_file(elf_path),
            "wasm": sha256_file(wasm_path),
            "gfc3": sha256_file(gfc3_path),
            "rust0": sha256_file(rust0_rs_path),
        },
        "bytes": {
            "elf64": elf_path.stat().st_size,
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
    elf_path: Path,
    wasm_path: Path,
    rust0_bin_path: Path,
) -> Dict[str, int]:
    # 1. Native ELF64
    elf_proc = run_cmd([str(elf_path)], cwd=repo_root, check=False)
    elf_exit = elf_proc.returncode

    # 2. Rust-0 native binary
    rust0_proc = run_cmd([str(rust0_bin_path)], cwd=repo_root, check=False)
    rust0_stdout_val = int(rust0_proc.stdout.strip())
    rust0_exit = rust0_proc.returncode
    if rust0_stdout_val != rust0_exit:
        raise RuntimeError(
            f"Rust-0 stdout ({rust0_stdout_val}) != exit code ({rust0_exit})"
        )

    # 3. Wasm32 via /usr/bin/node WebAssembly.instantiate
    wasm_proc = run_cmd(
        [NODE_BIN, "-e", WASM_RUNNER_JS, str(wasm_path)],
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
        "elf64": elf_exit,
        "rust0": rust0_exit,
        "wasm": wasm_val,
        "upqvm": vm_val,
    }


def main() -> int:
    repo_root = Path(__file__).resolve().parent.parent
    default_target_dir = os.environ.get("CARGO_TARGET_DIR") or str(repo_root / "target")
    parser = argparse.ArgumentParser(
        description="Stage-1 / Stage-2 self-hosting bootstrap verification for Gift."
    )
    parser.add_argument("--giftc", default=None, help="Path to giftc binary")
    parser.add_argument("--verifier", default=None, help="Path to gift-verifier binary")
    parser.add_argument(
        "--target-dir",
        default=default_target_dir,
        help="Cargo target directory (default: $CARGO_TARGET_DIR or <repo>/target)",
    )
    parser.add_argument(
        "--work-dir",
        default=None,
        help="Executable scratch directory for Pass 1 / Pass 2 outputs",
    )
    parser.add_argument("--json", action="store_true", help="Emit JSON report")
    args = parser.parse_args()

    target_dir = Path(args.target_dir)
    work_dir = Path(args.work_dir) if args.work_dir else (target_dir / "bootstrap_verify")
    driver_src = repo_root / "compiler" / "bootstrap_driver.gift"

    giftc, verifier = resolve_or_build_binaries(
        repo_root, args.giftc, args.verifier, target_dir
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

    # Step 2: Stage-1 Pass 1 compilation + Wall 2 GFC3 verification
    pass1 = compile_pass(
        repo_root=repo_root,
        giftc=giftc,
        verifier=verifier,
        driver_src=driver_src,
        pass_dir=work_dir / "pass1",
        compile_rust0_bin=True,
    )

    # Step 3: Stage-1 live execution across elf64, rust0, wasm, and UpqVm
    stage1_exec = execute_targets(
        repo_root=repo_root,
        giftc=giftc,
        driver_src=driver_src,
        elf_path=Path(str(pass1["elf64_path"])),
        wasm_path=Path(str(pass1["wasm_path"])),
        rust0_bin_path=Path(str(pass1["rust0_bin_path"])),
    )

    verdict_values = set(stage1_exec.values())
    if len(verdict_values) != 1:
        raise RuntimeError(f"Stage-1 cross-target parity mismatch: {stage1_exec}")
    verdict = next(iter(verdict_values))
    if verdict <= 0 or verdict > 255:
        raise RuntimeError(f"Expected non-zero exit byte in 1..=255, got {verdict}")

    # Step 4: Stage-2 clean Pass 2 reproducibility + bit-exact SHA-256 comparison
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
    for artifact in ("elf64", "wasm", "gfc3", "rust0"):
        matched = p1_sha[artifact] == p2_sha[artifact]
        repro_parity[artifact] = matched
        if not matched:
            raise RuntimeError(
                f"Stage-2 SHA-256 mismatch for {artifact}:\n"
                f"  Pass 1: {p1_sha[artifact]}\n"
                f"  Pass 2: {p2_sha[artifact]}"
            )

    # Also live-verify Pass 2 ELF64 and Wasm execution matches Stage-1 verdict
    p2_elf_exit = run_cmd([str(pass2["elf64_path"])], cwd=repo_root, check=False).returncode
    p2_wasm_val = int(
        run_cmd(
            [NODE_BIN, "-e", WASM_RUNNER_JS, str(pass2["wasm_path"])],
            cwd=repo_root,
            check=True,
        ).stdout.strip()
    )
    if p2_elf_exit != verdict or p2_wasm_val != verdict:
        raise RuntimeError(
            f"Stage-2 execution mismatch: elf64={p2_elf_exit}, wasm={p2_wasm_val}, expected={verdict}"
        )

    report = {
        "status": "PASS",
        "giftc": str(giftc),
        "verifier": str(verifier),
        "compiler_files_checked": len(check_results),
        "check_results": check_results,
        "stage1_verdict": verdict,
        "stage1_execution": stage1_exec,
        "stage2_execution": {"elf64": p2_elf_exit, "wasm": p2_wasm_val},
        "pass1_sha256": p1_sha,
        "pass2_sha256": p2_sha,
        "artifact_bytes": pass1["bytes"],
        "stage1_stage2_bit_exact": repro_parity,
        "gfc3_verifier": pass1["verifier_stdout"],
    }

    if args.json:
        print(json.dumps(report, indent=2))
        return 0

    print("=== Gift 3-Zone Self-Hosting Bootstrap Verification (Stage-1 / Stage-2) ===")
    print(f"giftc    : {giftc}")
    print(f"verifier : {verifier}")
    print(f"\n[1/4] Frontend Check ({len(check_results)}/10 compiler/**/*.gift files):")
    for item in check_results:
        print(f"  PASS (exit={item['exit_code']}) {item['file']}")
    print(f"\n[2/4] Wall 2 GFC3 Verification:")
    print(f"  {pass1['giftc_verify_stdout']}")
    print(f"  {pass1['verifier_stdout']}")
    print(f"\n[3/4] Stage-1 Live Cross-Target Parity (verdict={verdict}):")
    for target, code in stage1_exec.items():
        print(f"  {target:<6} : exit/result = {code}")
    print("  Parity : 100% IDENTICAL across elf64, rust0, wasm, and UpqVm")
    print(f"\n[4/4] Stage-2 Deterministic Reproducibility (Pass 1 vs Pass 2 SHA-256):")
    p1_bytes: Dict[str, int] = pass1["bytes"]  # type: ignore[assignment]
    for artifact in ("elf64", "wasm", "gfc3", "rust0"):
        print(
            f"  {artifact:<6} ({p1_bytes[artifact]:>5} bytes) : {p1_sha[artifact]} [BIT-EXACT]"
        )
    print(f"  Stage-2 live exec : elf64={p2_elf_exit}, wasm={p2_wasm_val} [MATCH]")
    print("\nBOOTSTRAP VERIFICATION: 100% PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
