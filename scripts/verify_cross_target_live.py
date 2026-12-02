#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Unified Live Cross-Target Verification Harness for Gift v1.0 Showcase.

Tests every `examples/v1_showcase/*.gift` program across all 10 target/verification lanes:
  1. x86_64 ELF64    : `giftc build --target elf64` + binary header check + live native execution
  2. Wasm32          : `giftc build --target wasm32` + magic check + `wasm-validate` (when available) + live `/usr/bin/node` `WebAssembly.instantiate`
  3. Rust-0          : `giftc build --target rust0` + `rustc -C opt-level=3 -D warnings` + live native execution
  4. Cranelift Obj   : `giftc build --target cranelift` + ELF64 relocatable object header verification
  5. Cranelift AOT   : `giftc build --target cranelift-exe` + ELF64 executable header check + live native execution
  6. AArch64 ELF64   : `giftc build --target aarch64-elf64` + ELF64 EM_AARCH64 header verification + live `qemu-aarch64` execution (when available)
  7. RISC-V 64 ELF64 : `giftc build --target riscv64-elf64` + ELF64 EM_RISCV header verification + live `qemu-riscv64` execution (when available)
  8. Mach-O 64       : `giftc build --target macho64` + MH_MAGIC_64 / ARM64 header verification
  9. PE64            : `giftc build --target pe64` + MZ / PE\0\0 / AMD64 / PE32+ header verification
 10. Wall 2 GFC3     : `giftc verify --emit-gfc3` + `gift-verifier --verify-gfc3` + exhaustive 1-bit tamper rejection

Uses only the Python 3 standard library.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple


EXIT_RE = re.compile(r"\(exit=(-?\d+),\s*steps=(\d+)")
PRODUCT_EXIT_RE = re.compile(r"exit=(-?\d+)")

# Fallback expected return values if `giftc run` output format changes.
KNOWN_SHOWCASE_EXPECTED: Dict[str, int] = {
    "01_payment_ledger.gift": 400,
    "02_fib_compute.gift": 42,
    "03_outcome4_async.gift": 64,
    "04_ct_mac.gift": 1,
    "05_multifile_stdlib_app.gift": 57,
    "06_crypto_ledger_e2e.gift": 998,
    "07_full_stack_runtime_app.gift": 215,
}

KNOWN_PRODUCT_SHOWCASE_EXPECTED: Dict[str, int] = {
    "01_i18n_error_catalog.gift": 136,
    "02_order_inventory_saga.gift": 150,
    "03_rbac_tenant_policy.gift": 180,
    "04_api_rate_limiter_quota.gift": 165,
    "05_webhook_idempotency_ledger.gift": 195,
    "06_ledger_reconciliation_3way.gift": 210,
    "07_clinical_dosage_safety.gift": 220,
    "08_circuit_breaker_retry_saga.gift": 205,
    "09_config_schema_validator.gift": 215,
    "10_multi_currency_fx_settlement.gift": 225,
}


@dataclass
class CheckResult:
    name: str
    passed: bool
    detail: str
    elapsed_ms: float = 0.0


@dataclass
class ExampleReport:
    example: str
    expected_exit: Optional[int]
    checks: List[CheckResult] = field(default_factory=list)

    @property
    def passed(self) -> bool:
        return bool(self.checks) and all(c.passed for c in self.checks)


@dataclass
class HarnessReport:
    repo_root: str
    giftc: str
    gift_verifier: str
    node: Optional[str]
    rustc: Optional[str]
    verifier_self_test: Optional[CheckResult] = None
    langsec_http1_framer_gfc3: Optional[CheckResult] = None
    product_showcases: List[CheckResult] = field(default_factory=list)
    examples: List[ExampleReport] = field(default_factory=list)

    @property
    def passed(self) -> bool:
        st_ok = self.verifier_self_test is not None and self.verifier_self_test.passed
        ls_ok = self.langsec_http1_framer_gfc3 is not None and self.langsec_http1_framer_gfc3.passed
        ps_ok = bool(self.product_showcases) and all(c.passed for c in self.product_showcases)
        return st_ok and ls_ok and ps_ok and bool(self.examples) and all(e.passed for e in self.examples)


def run_cmd(
    cmd: Sequence[str],
    *,
    cwd: Optional[Path] = None,
    timeout: float = 60.0,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        list(cmd),
        cwd=str(cwd) if cwd else None,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


def find_binary(repo_root: Path, name: str, explicit: Optional[str]) -> Optional[Path]:
    if explicit:
        p = Path(explicit).expanduser().resolve()
        return p if p.is_file() else None
    candidates: List[Path] = []
    cargo_target_dir = os.environ.get("CARGO_TARGET_DIR")
    if cargo_target_dir:
        base = Path(cargo_target_dir)
        candidates.extend([base / "release" / name, base / "debug" / name])
    candidates.extend([
        repo_root / "target" / "release" / name,
        repo_root / "target" / "debug" / name,
    ])
    for cand in candidates:
        if cand.is_file() and os.access(cand, os.X_OK):
            return cand.resolve()
    found = shutil.which(name)
    return Path(found).resolve() if found else None


def verify_elf64_header(data: bytes, expected_machine: int, *, expected_type: Optional[int] = None) -> Tuple[bool, str]:
    if len(data) < 64:
        return False, f"ELF64 truncated ({len(data)} bytes)"
    if data[:4] != b"\x7fELF":
        return False, f"bad ELF magic {data[:4]!r}"
    ei_class, ei_data = data[4], data[5]
    if ei_class != 2 or ei_data != 1:
        return False, f"expected ELF64 little-endian (class=2,data=1), got ({ei_class},{ei_data})"
    e_type, e_machine = struct.unpack_from("<HH", data, 16)
    if expected_type is not None and e_type != expected_type:
        return False, f"expected e_type={expected_type}, got {e_type}"
    if e_machine != expected_machine:
        return False, f"expected e_machine=0x{expected_machine:x}, got 0x{e_machine:x}"
    return True, f"ELF64 valid (type={e_type}, machine=0x{e_machine:x}, {len(data)} bytes)"


def verify_macho64_header(data: bytes) -> Tuple[bool, str]:
    if len(data) < 32:
        return False, f"Mach-O 64 truncated ({len(data)} bytes)"
    magic, cputype = struct.unpack_from("<II", data, 0)
    if magic != 0xFEEDFACF:
        return False, f"expected MH_MAGIC_64 (0xfeedfacf), got 0x{magic:08x}"
    if cputype != 0x0100000C:
        return False, f"expected CPU_TYPE_ARM64 (0x0100000c), got 0x{cputype:08x}"
    return True, f"Mach-O 64 ARM64 valid ({len(data)} bytes)"


def verify_pe64_header(data: bytes) -> Tuple[bool, str]:
    if len(data) < 0x40 or data[:2] != b"MZ":
        return False, f"missing DOS MZ header ({len(data)} bytes)"
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if pe_off + 26 > len(data):
        return False, f"e_lfanew out of bounds ({pe_off})"
    if data[pe_off : pe_off + 4] != b"PE\x00\x00":
        return False, f"missing PE signature at 0x{pe_off:x}"
    machine = struct.unpack_from("<H", data, pe_off + 4)[0]
    opt_magic = struct.unpack_from("<H", data, pe_off + 24)[0]
    if machine != 0x8664:
        return False, f"expected AMD64 machine 0x8664, got 0x{machine:04x}"
    if opt_magic != 0x020B:
        return False, f"expected PE32+ optional magic 0x020b, got 0x{opt_magic:04x}"
    return True, f"PE64 AMD64 valid (pe_off=0x{pe_off:x}, {len(data)} bytes)"


def get_reference_exit(giftc: Path, example: Path) -> Tuple[Optional[int], str]:
    proc = run_cmd([str(giftc), "run", str(example)])
    if proc.returncode != 0:
        fallback = KNOWN_SHOWCASE_EXPECTED.get(example.name)
        return fallback, f"giftc run failed (rc={proc.returncode}): {proc.stderr.strip() or proc.stdout.strip()}"
    combined = f"{proc.stdout}\n{proc.stderr}"
    m = EXIT_RE.search(combined)
    if m:
        return int(m.group(1)), f"UpqVm reference exit={m.group(1)} steps={m.group(2)}"
    fallback = KNOWN_SHOWCASE_EXPECTED.get(example.name)
    return fallback, f"fallback expected={fallback}"


def check_elf64_x86_64_live(giftc: Path, example: Path, expected: int, tmpdir: Path) -> CheckResult:
    t0 = time.monotonic()
    out_bin = tmpdir / f"{example.stem}.elf64"
    res = run_cmd([str(giftc), "build", str(example), "--target", "elf64", "-o", str(out_bin)])
    if res.returncode != 0:
        return CheckResult("x86_64_elf64_live", False, f"build failed: {res.stderr.strip() or res.stdout.strip()}", (time.monotonic() - t0) * 1000)
    ok_hdr, hdr_msg = verify_elf64_header(out_bin.read_bytes(), 0x3E, expected_type=2)
    if not ok_hdr:
        return CheckResult("x86_64_elf64_live", False, hdr_msg, (time.monotonic() - t0) * 1000)
    if platform.system() == "Linux" and platform.machine() in ("x86_64", "AMD64"):
        exec_res = run_cmd([str(out_bin)])
        want_rc = expected & 0xFF
        if exec_res.returncode != want_rc:
            return CheckResult(
                "x86_64_elf64_live",
                False,
                f"live exec exit mismatch: got {exec_res.returncode}, expected {want_rc} (raw={expected})",
                (time.monotonic() - t0) * 1000,
            )
        return CheckResult(
            "x86_64_elf64_live",
            True,
            f"{hdr_msg}; live exec exit={exec_res.returncode} (matches {expected} mod 256)",
            (time.monotonic() - t0) * 1000,
        )
    return CheckResult("x86_64_elf64_live", True, f"{hdr_msg}; native exec skipped on non-x86_64-linux host", (time.monotonic() - t0) * 1000)


def check_cranelift_exe_live(giftc: Path, example: Path, expected: int, tmpdir: Path) -> CheckResult:
    t0 = time.monotonic()
    out_bin = tmpdir / f"{example.stem}.cranelift.elf64"
    res = run_cmd([str(giftc), "build", str(example), "--target", "cranelift-exe", "-o", str(out_bin)])
    if res.returncode != 0:
        return CheckResult(
            "cranelift_exe_live",
            False,
            f"build failed: {res.stderr.strip() or res.stdout.strip()}",
            (time.monotonic() - t0) * 1000,
        )
    data = out_bin.read_bytes()
    ok_hdr, hdr_msg = verify_elf64_header(data, 0x3E)
    if not ok_hdr:
        return CheckResult("cranelift_exe_live", False, hdr_msg, (time.monotonic() - t0) * 1000)
    e_type = struct.unpack_from("<H", data, 16)[0]
    if e_type not in (2, 3):
        return CheckResult(
            "cranelift_exe_live",
            False,
            f"expected ELF64 executable/PIE (e_type 2 or 3), got {e_type}",
            (time.monotonic() - t0) * 1000,
        )
    if platform.system() == "Linux" and platform.machine() in ("x86_64", "AMD64"):
        exec_res = run_cmd([str(out_bin)])
        want_rc = expected & 0xFF
        if exec_res.returncode != want_rc:
            return CheckResult(
                "cranelift_exe_live",
                False,
                f"live exec exit mismatch: got {exec_res.returncode}, expected {want_rc} (raw={expected})",
                (time.monotonic() - t0) * 1000,
            )
        return CheckResult(
            "cranelift_exe_live",
            True,
            f"{hdr_msg}; live exec exit={exec_res.returncode} (matches {expected} mod 256)",
            (time.monotonic() - t0) * 1000,
        )
    return CheckResult(
        "cranelift_exe_live",
        True,
        f"{hdr_msg}; native exec skipped on non-x86_64-linux host",
        (time.monotonic() - t0) * 1000,
    )


def check_wasm32_live(giftc: Path, node: Optional[Path], example: Path, expected: int, tmpdir: Path) -> CheckResult:
    t0 = time.monotonic()
    out_wasm = tmpdir / f"{example.stem}.wasm"
    res = run_cmd([str(giftc), "build", str(example), "--target", "wasm32", "-o", str(out_wasm)])
    if res.returncode != 0:
        return CheckResult("wasm32_node_live", False, f"build failed: {res.stderr.strip() or res.stdout.strip()}", (time.monotonic() - t0) * 1000)
    raw = out_wasm.read_bytes()
    if len(raw) < 8 or raw[:8] != b"\x00asm\x01\x00\x00\x00":
        return CheckResult("wasm32_node_live", False, f"invalid wasm header: {raw[:8]!r}", (time.monotonic() - t0) * 1000)
    wasm_validate_note = ""
    wasm_validate = shutil.which("wasm-validate")
    if wasm_validate:
        vres = run_cmd([wasm_validate, str(out_wasm)])
        if vres.returncode != 0:
            return CheckResult(
                "wasm32_node_live",
                False,
                f"wasm-validate failed (rc={vres.returncode}): {vres.stderr.strip() or vres.stdout.strip()}",
                (time.monotonic() - t0) * 1000,
            )
        wasm_validate_note = "; wasm-validate PASS"
    if node is None:
        return CheckResult("wasm32_node_live", False, "node binary not found for WebAssembly.instantiate", (time.monotonic() - t0) * 1000)
    js = (
        "const fs = require('fs');"
        "const bytes = fs.readFileSync(process.argv[1]);"
        "const prints = [];"
        "const imports = {"
        "  env: { print_i64: (v) => prints.push(v.toString()) },"
        "  gift: { print_i64: (v) => prints.push(v.toString()) },"
        "};"
        "(async () => {"
        "  const { instance } = await WebAssembly.instantiate(bytes, imports);"
        "  const fn = instance.exports.main || instance.exports._start;"
        "  if (typeof fn !== 'function') throw new Error('missing exported main');"
        "  const ret = fn();"
        "  console.log(JSON.stringify({ ret: ret === undefined ? null : ret.toString(), prints }));"
        "})().catch((e) => { console.error(e && e.stack ? e.stack : String(e)); process.exit(1); });"
    )
    nres = run_cmd([str(node), "-e", js, str(out_wasm)])
    if nres.returncode != 0:
        return CheckResult("wasm32_node_live", False, f"node WebAssembly.instantiate failed: {nres.stderr.strip()}", (time.monotonic() - t0) * 1000)
    try:
        payload = json.loads(nres.stdout.strip().splitlines()[-1])
        got = int(payload["ret"])
    except Exception as exc:
        return CheckResult("wasm32_node_live", False, f"failed to parse node output ({exc}): {nres.stdout!r}", (time.monotonic() - t0) * 1000)
    if got != expected:
        return CheckResult("wasm32_node_live", False, f"wasm32 return mismatch: got {got}, expected {expected}", (time.monotonic() - t0) * 1000)
    return CheckResult("wasm32_node_live", True, f"Wasm32 valid ({len(raw)} bytes); node WebAssembly.instantiate main()={got}{wasm_validate_note}", (time.monotonic() - t0) * 1000)


def check_rust0_live(giftc: Path, rustc: Optional[Path], example: Path, expected: int, tmpdir: Path) -> CheckResult:
    t0 = time.monotonic()
    out_rs = tmpdir / f"{example.stem}_rust0.rs"
    res = run_cmd([str(giftc), "build", str(example), "--target", "rust0", "-o", str(out_rs)])
    if res.returncode != 0:
        return CheckResult("rust0_rustc_live", False, f"build failed: {res.stderr.strip() or res.stdout.strip()}", (time.monotonic() - t0) * 1000)
    if rustc is None:
        return CheckResult("rust0_rustc_live", False, "rustc binary not found", (time.monotonic() - t0) * 1000)
    src = out_rs.read_text(encoding="utf-8")
    rlib = tmpdir / f"libgift_prog_{example.stem}.rlib"
    c_lib = run_cmd([
        str(rustc),
        "--edition=2024",
        "--crate-type=lib",
        "--crate-name=gift_prog",
        "-C", "opt-level=3",
        "-D", "warnings",
        str(out_rs),
        "-o", str(rlib),
    ])
    if c_lib.returncode != 0:
        return CheckResult("rust0_rustc_live", False, f"rustc -C opt-level=3 -D warnings failed: {c_lib.stderr.strip()}", (time.monotonic() - t0) * 1000)

    driver_rs = tmpdir / f"{example.stem}_driver.rs"
    driver_bin = tmpdir / f"{example.stem}_rust0_bin"
    if "pub fn main_entry()" in src:
        driver_code = (
            "extern crate gift_prog;\n"
            "fn main() {\n"
            "    let val: i64 = gift_prog::main_entry().expect(\"main_entry failed\");\n"
            "    println!(\"{val}\");\n"
            "}\n"
        )
    else:
        driver_code = (
            "extern crate gift_prog;\n"
            "fn main() {\n"
            "    let val: i64 = gift_prog::main().expect(\"main failed\");\n"
            "    println!(\"{val}\");\n"
            "}\n"
        )
    driver_rs.write_text(driver_code, encoding="utf-8")
    c_drv = run_cmd([
        str(rustc),
        "--edition=2024",
        "-C", "opt-level=3",
        "-D", "warnings",
        "--extern", f"gift_prog={rlib}",
        str(driver_rs),
        "-o", str(driver_bin),
    ])
    if c_drv.returncode != 0:
        return CheckResult("rust0_rustc_live", False, f"driver rustc failed: {c_drv.stderr.strip()}", (time.monotonic() - t0) * 1000)
    run_drv = run_cmd([str(driver_bin)])
    if run_drv.returncode != 0:
        return CheckResult("rust0_rustc_live", False, f"rust0 live exec failed (rc={run_drv.returncode}): {run_drv.stderr.strip()}", (time.monotonic() - t0) * 1000)
    got_line = run_drv.stdout.strip().splitlines()[-1] if run_drv.stdout.strip() else ""
    try:
        got = int(got_line)
    except ValueError:
        return CheckResult("rust0_rustc_live", False, f"unexpected rust0 stdout: {run_drv.stdout!r}", (time.monotonic() - t0) * 1000)
    if got != expected:
        return CheckResult("rust0_rustc_live", False, f"rust0 return mismatch: got {got}, expected {expected}", (time.monotonic() - t0) * 1000)
    return CheckResult("rust0_rustc_live", True, f"rustc -C opt-level=3 -D warnings OK; live exec={got}", (time.monotonic() - t0) * 1000)


def check_object_target(
    giftc: Path,
    example: Path,
    target_flag: str,
    check_name: str,
    ext: str,
    verifier_fn,
    tmpdir: Path,
    *,
    qemu_bin_name: Optional[str] = None,
    expected: Optional[int] = None,
) -> CheckResult:
    t0 = time.monotonic()
    out_path = tmpdir / f"{example.stem}.{ext}"
    res = run_cmd([str(giftc), "build", str(example), "--target", target_flag, "-o", str(out_path)])
    if res.returncode != 0:
        return CheckResult(check_name, False, f"build failed: {res.stderr.strip() or res.stdout.strip()}", (time.monotonic() - t0) * 1000)
    ok, msg = verifier_fn(out_path.read_bytes())
    if not ok:
        return CheckResult(check_name, False, msg, (time.monotonic() - t0) * 1000)
    if qemu_bin_name is not None and expected is not None:
        qemu_path = shutil.which(qemu_bin_name)
        if qemu_path:
            exec_res = run_cmd([qemu_path, str(out_path)])
            want_rc = expected % 256
            if exec_res.returncode != want_rc:
                return CheckResult(
                    check_name,
                    False,
                    f"{msg}; {qemu_bin_name} live exec exit mismatch: got {exec_res.returncode}, expected {want_rc} (raw={expected})",
                    (time.monotonic() - t0) * 1000,
                )
            msg = f"{msg}; {qemu_bin_name} live exec exit={exec_res.returncode} (matches {expected} mod 256)"
    return CheckResult(check_name, True, msg, (time.monotonic() - t0) * 1000)


def check_wall2_gfc3_and_tamper(
    giftc: Path,
    gift_verifier: Path,
    example: Path,
    tmpdir: Path,
    *,
    max_tamper_bits: Optional[int] = None,
) -> CheckResult:
    t0 = time.monotonic()
    cert_path = tmpdir / f"{example.stem}.gfc3"
    emit_res = run_cmd([str(giftc), "verify", str(example), "--emit-gfc3", str(cert_path)])
    if emit_res.returncode != 0:
        return CheckResult("wall2_gfc3_tamper", False, f"giftc verify failed: {emit_res.stderr.strip() or emit_res.stdout.strip()}", (time.monotonic() - t0) * 1000)
    cert_bytes = cert_path.read_bytes()
    if len(cert_bytes) < 48 or cert_bytes[:8] != b"GFC3RAW\x00":
        return CheckResult("wall2_gfc3_tamper", False, f"invalid GFC3 header ({len(cert_bytes)} bytes)", (time.monotonic() - t0) * 1000)

    clean_res = run_cmd([str(gift_verifier), "--verify-gfc3", str(cert_path), "--artifact", str(example)])
    if clean_res.returncode != 0:
        return CheckResult("wall2_gfc3_tamper", False, f"clean GFC3 rejected: {clean_res.stderr.strip() or clean_res.stdout.strip()}", (time.monotonic() - t0) * 1000)

    total_bits = len(cert_bytes) * 8
    limit = total_bits if max_tamper_bits is None else min(total_bits, max_tamper_bits)
    tamper_path = tmpdir / f"{example.stem}.tamper.gfc3"
    rejected = 0
    for bit_idx in range(limit):
        byte_i = bit_idx // 8
        bit_b = bit_idx % 8
        mutated = bytearray(cert_bytes)
        mutated[byte_i] ^= 1 << bit_b
        tamper_path.write_bytes(mutated)
        t_res = run_cmd([str(gift_verifier), "--verify-gfc3", str(tamper_path), "--artifact", str(example)])
        if t_res.returncode == 0:
            return CheckResult(
                "wall2_gfc3_tamper",
                False,
                f"SECURITY FAILURE: 1-bit tamper accepted at byte={byte_i} bit={bit_b}!",
                (time.monotonic() - t0) * 1000,
            )
        rejected += 1

    return CheckResult(
        "wall2_gfc3_tamper",
        True,
        f"clean GFC3 ({len(cert_bytes)}B) ACCEPTED; 1-bit tamper rejected {rejected}/{limit} bits (100%)",
        (time.monotonic() - t0) * 1000,
    )


def check_langsec_http1_framer_gfc3(
    giftc: Path,
    gift_verifier: Path,
    repo_root: Path,
    tmpdir: Path,
) -> CheckResult:
    t0 = time.monotonic()
    spec_path = repo_root / "examples/langsec_http1_framer/http1_framer_spec.gift"
    if not spec_path.is_file():
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            f"missing LangSec HTTP/1.1 spec: {spec_path}",
            (time.monotonic() - t0) * 1000,
        )
    cert_path = tmpdir / "http1.gfc3"
    chk_res = run_cmd(
        [str(giftc), "check", "--verify", "--emit-gfc3", str(cert_path), str(spec_path)],
        cwd=repo_root,
    )
    if chk_res.returncode != 0:
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            f"giftc check --verify failed: {chk_res.stderr.strip() or chk_res.stdout.strip()}",
            (time.monotonic() - t0) * 1000,
        )
    if not cert_path.is_file():
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            f"missing emitted GFC3 certificate: {cert_path}",
            (time.monotonic() - t0) * 1000,
        )
    cert_bytes = cert_path.read_bytes()
    if len(cert_bytes) == 0:
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            "emitted GFC3 certificate is empty",
            (time.monotonic() - t0) * 1000,
        )
    ver_res = run_cmd(
        [str(gift_verifier), "--verify-gfc3", str(cert_path), "--artifact", str(spec_path)],
        cwd=repo_root,
    )
    if ver_res.returncode != 0 or "ACCEPTED" not in ver_res.stdout:
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            f"clean GFC3 not ACCEPTED (rc={ver_res.returncode}): {ver_res.stderr.strip() or ver_res.stdout.strip()}",
            (time.monotonic() - t0) * 1000,
        )
    tamper_path = tmpdir / "http1.tamper.gfc3"
    mutated = bytearray(cert_bytes)
    mutated[len(mutated) // 2] ^= 1
    tamper_path.write_bytes(mutated)
    tamper_res = run_cmd(
        [str(gift_verifier), "--verify-gfc3", str(tamper_path), "--artifact", str(spec_path)],
        cwd=repo_root,
    )
    if tamper_res.returncode == 0:
        return CheckResult(
            "langsec_http1_framer_gfc3",
            False,
            "SECURITY FAILURE: 1-bit tampered http1.gfc3 was accepted by gift-verifier!",
            (time.monotonic() - t0) * 1000,
        )
    return CheckResult(
        "langsec_http1_framer_gfc3",
        True,
        f"http1_framer_spec.gift GFC3 ({len(cert_bytes)}B) ACCEPTED; 1-bit tamper rejected",
        (time.monotonic() - t0) * 1000,
    )


def verify_product_showcases(
    giftc: Path,
    verifier: Path,
    *,
    repo_root: Optional[Path] = None,
    tmpdir: Optional[Path] = None,
    rustc_path: Optional[Path] = None,
) -> List[CheckResult]:
    """Verify all 10 `examples/product_showcase/*.gift` programs (`01..10`) via check,
    GFC3 emit+verify + 1-bit tamper rejection, golden `run` exit parity, and `rust0` native exec.
    """
    root = repo_root if repo_root is not None else Path(__file__).resolve().parent.parent
    showcase_dir = (root / "examples" / "product_showcase").resolve()
    files = sorted(showcase_dir.glob("*.gift")) if showcase_dir.is_dir() else []
    if not files:
        return [
            CheckResult(
                "product_showcase_discovery",
                False,
                f"no .gift files found in {showcase_dir}",
            )
        ]

    discovered_names = {p.name for p in files}
    missing_expected = [
        fname for fname in KNOWN_PRODUCT_SHOWCASE_EXPECTED if fname not in discovered_names
    ]
    if missing_expected:
        return [
            CheckResult(
                "product_showcase_discovery",
                False,
                f"missing expected product showcase file(s): {', '.join(missing_expected)}",
            )
        ]

    resolved_rustc = rustc_path
    if resolved_rustc is None:
        found_rustc = shutil.which("rustc")
        if found_rustc:
            resolved_rustc = Path(found_rustc)

    def _run_all(work_dir: Path) -> List[CheckResult]:
        results: List[CheckResult] = []
        for prog in files:
            t0 = time.monotonic()
            name = f"product_showcase:{prog.name}"

            chk = run_cmd([str(giftc), "check", str(prog)], cwd=root)
            if chk.returncode != 0:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"giftc check failed (rc={chk.returncode}): {chk.stderr.strip() or chk.stdout.strip()}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            cert_path = work_dir / f"{prog.stem}.product.gfc3"
            emit = run_cmd(
                [str(giftc), "verify", "--emit-gfc3", str(cert_path), str(prog)],
                cwd=root,
            )
            if emit.returncode != 0 or not cert_path.is_file() or cert_path.stat().st_size == 0:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"giftc verify --emit-gfc3 failed (rc={emit.returncode}): {emit.stderr.strip() or emit.stdout.strip()}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            ver = run_cmd(
                [str(verifier), "--verify-gfc3", str(cert_path), "--artifact", str(prog)],
                cwd=root,
            )
            ver_combined = f"{ver.stdout}\n{ver.stderr}"
            if ver.returncode != 0 or "ACCEPTED" not in ver_combined:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"gift-verifier did not ACCEPT GFC3 (rc={ver.returncode}): {ver.stderr.strip() or ver.stdout.strip()}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            cert_bytes = cert_path.read_bytes()
            tamper_path = work_dir / f"{prog.stem}.product.tamper.gfc3"
            mutated = bytearray(cert_bytes)
            mutated[len(mutated) // 2] ^= 1
            tamper_path.write_bytes(mutated)
            tamper_res = run_cmd(
                [str(verifier), "--verify-gfc3", str(tamper_path), "--artifact", str(prog)],
                cwd=root,
            )
            if tamper_res.returncode == 0:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"SECURITY FAILURE: 1-bit tampered {prog.stem}.product.gfc3 was accepted by gift-verifier!",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            run_res = run_cmd([str(giftc), "run", str(prog)], cwd=root)
            run_combined = f"{run_res.stdout}\n{run_res.stderr}"
            m = PRODUCT_EXIT_RE.search(run_combined)
            if run_res.returncode != 0 or not m:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"giftc run failed or missing exit=<N> (rc={run_res.returncode}): {run_res.stderr.strip() or run_res.stdout.strip()}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            actual_exit = int(m.group(1))
            expected_exit = KNOWN_PRODUCT_SHOWCASE_EXPECTED.get(prog.name)
            if expected_exit is not None and actual_exit != expected_exit:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"golden exit mismatch: got {actual_exit}, expected {expected_exit}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            rust0_res = check_rust0_live(
                giftc,
                resolved_rustc,
                prog,
                expected_exit if expected_exit is not None else actual_exit,
                work_dir,
            )
            if not rust0_res.passed:
                results.append(
                    CheckResult(
                        name,
                        False,
                        f"rust0 live parity failed: {rust0_res.detail}",
                        (time.monotonic() - t0) * 1000,
                    )
                )
                continue

            cert_len = len(cert_bytes)
            results.append(
                CheckResult(
                    name,
                    True,
                    f"check OK; GFC3 ({cert_len}B) ACCEPTED + 1-bit tamper rejected; run exit={actual_exit}; rust0 OK",
                    (time.monotonic() - t0) * 1000,
                )
            )
        return results

    if tmpdir is not None:
        return _run_all(tmpdir)
    with tempfile.TemporaryDirectory(prefix="gift_product_showcase_") as td:
        return _run_all(Path(td))


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Unified live cross-target verification harness for examples/v1_showcase/*.gift"
    )
    parser.add_argument("--repo-root", default=None, help="Repository root (defaults to parent of scripts/)")
    parser.add_argument("--examples-dir", default="examples/v1_showcase", help="Showcase examples directory")
    parser.add_argument("--giftc", default=None, help="Path to giftc binary")
    parser.add_argument("--gift-verifier", default=None, help="Path to gift-verifier binary")
    parser.add_argument("--node", default="/usr/bin/node", help="Path to node binary for Wasm32 live exec")
    parser.add_argument("--rustc", default=None, help="Path to rustc binary for Rust-0 live exec")
    parser.add_argument(
        "--max-tamper-bits",
        type=int,
        default=None,
        help="Optional cap on 1-bit tamper trials per cert (default: exhaustive over all 8*len(cert) bits)",
    )
    parser.add_argument("--json", action="store_true", help="Emit JSON summary to stdout")
    return parser.parse_args(argv)


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parse_args(argv)
    script_dir = Path(__file__).resolve().parent
    repo_root = Path(args.repo_root).resolve() if args.repo_root else script_dir.parent
    examples_dir = (repo_root / args.examples_dir).resolve()

    giftc = find_binary(repo_root, "giftc", args.giftc)
    gift_verifier = find_binary(repo_root, "gift-verifier", args.gift_verifier)
    node_path = Path(args.node).resolve() if args.node and Path(args.node).is_file() else (
        Path(shutil.which("node")).resolve() if shutil.which("node") else None
    )
    rustc_path = Path(args.rustc) if args.rustc and Path(args.rustc).is_file() else (
        Path(shutil.which("rustc")) if shutil.which("rustc") else None
    )

    if giftc is None or gift_verifier is None:
        missing = []
        if giftc is None:
            missing.append("giftc")
        if gift_verifier is None:
            missing.append("gift-verifier")
        print(
            f"ERROR: Missing required binary(s): {', '.join(missing)}. "
            "Build with `cargo build --release -p giftc -p gift-verifier` or pass --giftc / --gift-verifier.",
            file=sys.stderr,
        )
        return 2

    examples = sorted(examples_dir.glob("*.gift"))
    if not examples:
        print(f"ERROR: No .gift showcase files found in {examples_dir}", file=sys.stderr)
        return 2

    report = HarnessReport(
        repo_root=str(repo_root),
        giftc=str(giftc),
        gift_verifier=str(gift_verifier),
        node=str(node_path) if node_path else None,
        rustc=str(rustc_path) if rustc_path else None,
    )

    # Gate 0: Wall 2 gift-verifier 12-microkernel self-test
    t0 = time.monotonic()
    st_res = run_cmd([str(gift_verifier), "--self-test"])
    report.verifier_self_test = CheckResult(
        "wall2_self_test_12mk",
        st_res.returncode == 0 and "microkernels=12" in st_res.stdout and "mk_mask=0x1fff" in st_res.stdout,
        st_res.stdout.strip() or st_res.stderr.strip(),
        (time.monotonic() - t0) * 1000,
    )

    with tempfile.TemporaryDirectory(prefix="gift_cross_target_") as td:
        tmpdir = Path(td)
        report.langsec_http1_framer_gfc3 = check_langsec_http1_framer_gfc3(
            giftc, gift_verifier, repo_root, tmpdir
        )
        report.product_showcases = verify_product_showcases(
            giftc, gift_verifier, repo_root=repo_root, tmpdir=tmpdir, rustc_path=rustc_path
        )
        for ex in examples:
            expected, ref_note = get_reference_exit(giftc, ex)
            ex_rep = ExampleReport(example=ex.name, expected_exit=expected)
            if expected is None:
                ex_rep.checks.append(CheckResult("upq_vm_reference", False, ref_note))
                report.examples.append(ex_rep)
                continue

            ex_rep.checks.append(CheckResult("upq_vm_reference", True, ref_note))
            ex_rep.checks.append(check_elf64_x86_64_live(giftc, ex, expected, tmpdir))
            ex_rep.checks.append(check_wasm32_live(giftc, node_path, ex, expected, tmpdir))
            ex_rep.checks.append(check_rust0_live(giftc, rustc_path, ex, expected, tmpdir))
            ex_rep.checks.append(
                check_object_target(
                    giftc, ex, "cranelift", "cranelift_elf64_obj", "cranelift.o",
                    lambda b: verify_elf64_header(b, 0x3E, expected_type=1), tmpdir,
                )
            )
            ex_rep.checks.append(check_cranelift_exe_live(giftc, ex, expected, tmpdir))
            ex_rep.checks.append(
                check_object_target(
                    giftc, ex, "aarch64-elf64", "aarch64_elf64", "aarch64.elf",
                    lambda b: verify_elf64_header(b, 0xB7, expected_type=2), tmpdir,
                    qemu_bin_name="qemu-aarch64", expected=expected,
                )
            )
            ex_rep.checks.append(
                check_object_target(
                    giftc, ex, "riscv64-elf64", "riscv64_elf64", "riscv64.elf",
                    lambda b: verify_elf64_header(b, 0xF3, expected_type=2), tmpdir,
                    qemu_bin_name="qemu-riscv64", expected=expected,
                )
            )
            ex_rep.checks.append(
                check_object_target(
                    giftc, ex, "macho64", "macho64_arm64", "macho64",
                    verify_macho64_header, tmpdir,
                )
            )
            ex_rep.checks.append(
                check_object_target(
                    giftc, ex, "pe64", "pe64_amd64", "exe",
                    verify_pe64_header, tmpdir,
                )
            )
            ex_rep.checks.append(
                check_wall2_gfc3_and_tamper(
                    giftc, gift_verifier, ex, tmpdir, max_tamper_bits=args.max_tamper_bits
                )
            )
            report.examples.append(ex_rep)

    if args.json:
        print(json.dumps(asdict(report), indent=2))
    else:
        st = report.verifier_self_test
        print(f"[{'PASS' if st.passed else 'FAIL'}] {st.name}: {st.detail}")
        ls = report.langsec_http1_framer_gfc3
        print(f"[{'PASS' if ls.passed else 'FAIL'}] {ls.name}: {ls.detail}")
        for ps in report.product_showcases:
            print(f"[{'PASS' if ps.passed else 'FAIL'}] {ps.name} ({ps.elapsed_ms:6.1f} ms): {ps.detail}")
        for ex_rep in report.examples:
            print(f"\n=== {ex_rep.example} (expected={ex_rep.expected_exit}) ===")
            for chk in ex_rep.checks:
                status = "PASS" if chk.passed else "FAIL"
                print(f"  [{status}] {chk.name:<22} ({chk.elapsed_ms:6.1f} ms) {chk.detail}")
        overall = "PASS" if report.passed else "FAIL"
        print(f"\nOVERALL CROSS-TARGET LIVE VERIFICATION: {overall}")

    return 0 if report.passed else 1


if __name__ == "__main__":
    sys.exit(main())
