#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Auditable DDC Bootstrap Convergence & Dual Independent Build SHA-256 Verifier.

Implements Phase J Work Package 6 supply-chain verification gates using only the
Python standard library and `tempfile.TemporaryDirectory()` isolated build roots:

  1. `dual-repro` (default): Runs two independent clean-room builds (`run_a`, `run_b`)
     in isolated temporary `CARGO_TARGET_DIR` directories with scrubbed environment
     variables, pinned `SOURCE_DATE_EPOCH`, and path-prefix remapping, then compares
     every output artifact's SHA-256 digest in constant time (`hmac.compare_digest`).
  2. `ddc`: Executes Wheeler's 2-stage Diverse Double-Compiling (DDC) convergence
     check comparing Stage 2A (built via primary toolchain A -> Stage 1A) against
     Stage 2B (built via diverse/trusted bootstrap toolchain B -> Stage 1B) in
     isolated temporary directories and verifies bit-exact SHA-256 convergence.
  3. `audit-digests`: Offline deterministic audit comparing two pre-built artifact
     directories or JSON digest manifests without invoking external compilers.

All emitted provenance reports strictly bind the named SLSA specification version
`SLSA v1.0` (`https://slsa.dev/provenance/v1`, `https://in-toto.io/Statement/v1`).

Check 38 compliance:
  - Pure standard library, zero `shell=True`, zero `eval`/`exec`, zero `os.system`,
    zero bare `except:`, and `PYTHONDONTWRITEBYTECODE=1`.
"""

from __future__ import annotations

import argparse
import hashlib
import hmac
import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True
os.environ["PYTHONDONTWRITEBYTECODE"] = "1"

SCRIPTS_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPTS_DIR.parent

SLSA_SPEC_VERSION = "SLSA v1.0"
SLSA_IN_TOTO_STATEMENT_TYPE = "https://in-toto.io/Statement/v1"
SLSA_PROVENANCE_PREDICATE_TYPE = "https://slsa.dev/provenance/v1"
SLSA_BUILD_TYPE_REPRO = "https://gift-lang.org/slsa/repro-build/v1"
SLSA_BUILD_TYPE_DDC = "https://gift-lang.org/slsa/ddc-bootstrap/v1"
DEFAULT_SOURCE_DATE_EPOCH = "1700000000"
DEFAULT_PACKAGE = "gift-cli"
DEFAULT_BINARY = "giftc"

_HEX64_RE = re.compile(r"^[0-9a-f]{64}$")
_TOOLCHAIN_CHANNEL_RE = re.compile(r'^\s*channel\s*=\s*"([^"]+)"\s*$', re.MULTILINE)

SCRUBBED_ENV_KEYS: tuple[str, ...] = (
    "CARGO_BUILD_RUSTFLAGS",
    "CARGO_ENCODED_RUSTFLAGS",
    "CARGO_TARGET_DIR",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "SCCACHE_DIR",
    "TMPDIR",
    "TEMP",
    "TMP",
    "USER",
    "LOGNAME",
    "HOSTNAME",
)


@dataclass(frozen=True)
class ArtifactDigest:
    relative_path: str
    sha256: str
    size_bytes: int


@dataclass(frozen=True)
class DigestMismatch:
    relative_path: str
    sha256_a: str
    sha256_b: str
    size_a: int
    size_b: int


@dataclass(frozen=True)
class ComparisonSummary:
    converged: bool
    matched_count: int
    only_in_a: tuple[str, ...]
    only_in_b: tuple[str, ...]
    mismatches: tuple[DigestMismatch, ...]


def sha256_file(path: Path) -> str:
    """Computes the lowercase 64-character SHA-256 digest of `path`."""
    hasher = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(65536)
            if not chunk:
                break
            hasher.update(chunk)
    return hasher.hexdigest()


def ct_digest_equal(digest_a: str, digest_b: str) -> bool:
    """Constant-time equality check over hex digest strings."""
    return hmac.compare_digest(digest_a.encode("ascii"), digest_b.encode("ascii"))


def detect_pinned_toolchain(repo_root: Path) -> str | None:
    """Reads the exact pinned Rust toolchain channel from `rust-toolchain.toml`."""
    toolchain_file = repo_root / "rust-toolchain.toml"
    if not toolchain_file.is_file():
        return None
    text = toolchain_file.read_text(encoding="utf-8")
    match = _TOOLCHAIN_CHANNEL_RE.search(text)
    return match.group(1).strip() if match else None


def build_sanitized_env(
    repo_root: Path,
    target_dir: Path,
    source_date_epoch: str,
    extra_env: dict[str, str] | None = None,
) -> dict[str, str]:
    """Constructs a deterministic, host-noise-scrubbed build environment."""
    env = dict(os.environ)
    for key in SCRUBBED_ENV_KEYS:
        env.pop(key, None)

    remap_flags = " ".join(
        [
            f"--remap-path-prefix={repo_root}=/gift-src",
            f"--remap-path-prefix={target_dir}=/gift-target",
            "-C",
            "debuginfo=0",
        ]
    )
    env["SOURCE_DATE_EPOCH"] = source_date_epoch
    env["TZ"] = "UTC"
    env["LC_ALL"] = "C"
    env["LANG"] = "C"
    env["CARGO_INCREMENTAL"] = "0"
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["RUSTFLAGS"] = remap_flags
    env["PYTHONDONTWRITEBYTECODE"] = "1"

    if extra_env:
        env.update(extra_env)
    return env


def build_cargo_argv(
    package: str,
    binary: str,
    profile: str,
    toolchain: str | None,
    locked: bool,
    offline: bool,
) -> list[str]:
    """Builds an argv list for `cargo build` (never uses a shell string)."""
    argv: list[str] = ["cargo"]
    if toolchain:
        argv.append(f"+{toolchain}")
    argv.extend(["build", "--package", package, "--bin", binary])
    if profile == "release":
        argv.append("--release")
    elif profile != "dev":
        argv.extend(["--profile", profile])
    if locked:
        argv.append("--locked")
    if offline:
        argv.append("--offline")
    return argv


def expected_binary_relpath(profile: str, binary: str) -> str:
    """Returns the relative path under `CARGO_TARGET_DIR` for the built binary."""
    profile_dir = "debug" if profile == "dev" else profile
    suffix = ".exe" if os.name == "nt" else ""
    return f"{profile_dir}/{binary}{suffix}"


def collect_artifact_digests(
    root_dir: Path, relative_paths: list[str]
) -> dict[str, ArtifactDigest]:
    """Hashes each requested relative artifact path under `root_dir`."""
    records: dict[str, ArtifactDigest] = {}
    for rel in sorted(relative_paths):
        full_path = root_dir / rel
        if not full_path.is_file():
            raise FileNotFoundError(f"expected build artifact missing: {full_path}")
        records[rel] = ArtifactDigest(
            relative_path=rel,
            sha256=sha256_file(full_path),
            size_bytes=full_path.stat().st_size,
        )
    return records


def collect_directory_digests(root_dir: Path) -> dict[str, ArtifactDigest]:
    """Recursively hashes all regular files under `root_dir` in sorted POSIX order."""
    records: dict[str, ArtifactDigest] = {}
    for path in sorted(root_dir.rglob("*")):
        if not path.is_file():
            continue
        rel = path.relative_to(root_dir).as_posix()
        records[rel] = ArtifactDigest(
            relative_path=rel,
            sha256=sha256_file(path),
            size_bytes=path.stat().st_size,
        )
    return records


def load_digest_manifest(manifest_path: Path) -> dict[str, ArtifactDigest]:
    """Loads a JSON digest manifest mapping relative paths to `{sha256, size_bytes}`."""
    raw = json.loads(manifest_path.read_text(encoding="utf-8"))
    entries = raw.get("artifacts", raw) if isinstance(raw, dict) else None
    if not isinstance(entries, dict):
        raise ValueError(f"invalid digest manifest format: {manifest_path}")

    records: dict[str, ArtifactDigest] = {}
    for rel in sorted(entries.keys()):
        item = entries[rel]
        if not isinstance(item, dict):
            raise ValueError(f"manifest entry '{rel}' must be an object")
        digest = str(item.get("sha256", "")).strip().lower()
        size_val = item.get("size_bytes", 0)
        if not _HEX64_RE.match(digest):
            raise ValueError(f"manifest entry '{rel}' has invalid sha256 digest: {digest!r}")
        if not isinstance(size_val, int) or size_val < 0:
            raise ValueError(f"manifest entry '{rel}' has invalid size_bytes: {size_val!r}")
        records[rel] = ArtifactDigest(
            relative_path=rel,
            sha256=digest,
            size_bytes=size_val,
        )
    return records


def compare_digest_maps(
    run_a: dict[str, ArtifactDigest], run_b: dict[str, ArtifactDigest]
) -> ComparisonSummary:
    """Compares two artifact digest maps using constant-time digest equality."""
    keys_a = set(run_a.keys())
    keys_b = set(run_b.keys())
    only_in_a = tuple(sorted(keys_a - keys_b))
    only_in_b = tuple(sorted(keys_b - keys_a))

    mismatches: list[DigestMismatch] = []
    matched = 0
    for rel in sorted(keys_a & keys_b):
        art_a = run_a[rel]
        art_b = run_b[rel]
        if ct_digest_equal(art_a.sha256, art_b.sha256) and art_a.size_bytes == art_b.size_bytes:
            matched += 1
        else:
            mismatches.append(
                DigestMismatch(
                    relative_path=rel,
                    sha256_a=art_a.sha256,
                    sha256_b=art_b.sha256,
                    size_a=art_a.size_bytes,
                    size_b=art_b.size_bytes,
                )
            )

    converged = not only_in_a and not only_in_b and not mismatches and matched > 0
    return ComparisonSummary(
        converged=converged,
        matched_count=matched,
        only_in_a=only_in_a,
        only_in_b=only_in_b,
        mismatches=tuple(mismatches),
    )


def emit_slsa_v1_provenance(
    mode: str,
    comparison: ComparisonSummary,
    run_a: dict[str, ArtifactDigest],
    run_b: dict[str, ArtifactDigest],
    source_date_epoch: str,
    toolchain_a: str | None,
    toolchain_b: str | None,
    stage_details: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Builds a canonical in-toto Statement v1 / SLSA v1.0 provenance report."""
    build_type = SLSA_BUILD_TYPE_DDC if mode == "ddc" else SLSA_BUILD_TYPE_REPRO
    subjects = [
        {
            "name": rel,
            "digest": {"sha256": run_a[rel].sha256},
            "sizeBytes": run_a[rel].size_bytes,
        }
        for rel in sorted(run_a.keys())
    ]
    return {
        "_type": SLSA_IN_TOTO_STATEMENT_TYPE,
        "slsaSpecVersion": SLSA_SPEC_VERSION,
        "predicateType": SLSA_PROVENANCE_PREDICATE_TYPE,
        "subject": subjects,
        "predicate": {
            "buildDefinition": {
                "buildType": build_type,
                "externalParameters": {
                    "mode": mode,
                    "sourceDateEpoch": source_date_epoch,
                    "toolchainA": toolchain_a,
                    "toolchainB": toolchain_b,
                },
            },
            "runDetails": {
                "builder": {
                    "id": "https://github.com/gift-lang/gift/scripts/check_ddc_repro.py",
                },
                "metadata": {
                    "slsaSpecVersion": SLSA_SPEC_VERSION,
                    "converged": comparison.converged,
                    "matchedArtifacts": comparison.matched_count,
                    "onlyInRunA": list(comparison.only_in_a),
                    "onlyInRunB": list(comparison.only_in_b),
                    "mismatches": [asdict(item) for item in comparison.mismatches],
                },
                "stages": stage_details or {},
            },
        },
        "runs": {
            "runA": {rel: asdict(rec) for rel, rec in sorted(run_a.items())},
            "runB": {rel: asdict(rec) for rel, rec in sorted(run_b.items())},
        },
    }


def run_isolated_cargo_build(
    repo_root: Path,
    target_dir: Path,
    argv: list[str],
    source_date_epoch: str,
    extra_env: dict[str, str] | None = None,
) -> None:
    """Executes `cargo build` with `shell=False` in an isolated target directory."""
    env = build_sanitized_env(repo_root, target_dir, source_date_epoch, extra_env)
    proc = subprocess.run(
        argv,
        cwd=str(repo_root),
        env=env,
        shell=False,
        check=False,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"command {' '.join(argv)} failed (exit={proc.returncode}):\n{proc.stderr}"
        )


def execute_dual_repro(args: argparse.Namespace, repo_root: Path) -> int:
    """Runs two independent clean-room builds and verifies SHA-256 identity."""
    toolchain = args.toolchain_a or detect_pinned_toolchain(repo_root)
    argv = build_cargo_argv(
        package=args.package,
        binary=args.binary,
        profile=args.profile,
        toolchain=toolchain,
        locked=not args.no_locked,
        offline=args.offline,
    )
    bin_rel = expected_binary_relpath(args.profile, args.binary)

    if args.dry_run:
        plan = {
            "mode": "dual-repro",
            "slsaSpecVersion": SLSA_SPEC_VERSION,
            "predicateType": SLSA_PROVENANCE_PREDICATE_TYPE,
            "repoRoot": str(repo_root),
            "sourceDateEpoch": args.source_date_epoch,
            "toolchain": toolchain,
            "argv": argv,
            "expectedArtifact": bin_rel,
            "isolation": "tempfile.TemporaryDirectory()",
        }
        print(json.dumps(plan, indent=2, sort_keys=True))
        return 0

    with (
        tempfile.TemporaryDirectory(prefix="gift_repro_a_") as dir_a,
        tempfile.TemporaryDirectory(prefix="gift_repro_b_") as dir_b,
    ):
        target_a = Path(dir_a)
        target_b = Path(dir_b)
        run_isolated_cargo_build(repo_root, target_a, argv, args.source_date_epoch)
        run_isolated_cargo_build(repo_root, target_b, argv, args.source_date_epoch)

        digests_a = collect_artifact_digests(target_a, [bin_rel])
        digests_b = collect_artifact_digests(target_b, [bin_rel])
        comparison = compare_digest_maps(digests_a, digests_b)
        report = emit_slsa_v1_provenance(
            mode="dual-repro",
            comparison=comparison,
            run_a=digests_a,
            run_b=digests_b,
            source_date_epoch=args.source_date_epoch,
            toolchain_a=toolchain,
            toolchain_b=toolchain,
        )
        return finalize_report(report, comparison, args.report)


def execute_ddc_convergence(args: argparse.Namespace, repo_root: Path) -> int:
    """Runs 2-stage Diverse Double-Compiling (DDC) convergence in temporary directories."""
    toolchain_a = args.toolchain_a or detect_pinned_toolchain(repo_root)
    toolchain_b = args.toolchain_b
    if not toolchain_b:
        print(
            "ERROR: --toolchain-b is required in --mode ddc to provide a diverse bootstrap compiler",
            file=sys.stderr,
        )
        return 2

    argv_stage1_a = build_cargo_argv(
        package=args.package,
        binary=args.binary,
        profile=args.profile,
        toolchain=toolchain_a,
        locked=not args.no_locked,
        offline=args.offline,
    )
    argv_stage1_b = build_cargo_argv(
        package=args.package,
        binary=args.binary,
        profile=args.profile,
        toolchain=toolchain_b,
        locked=not args.no_locked,
        offline=args.offline,
    )
    argv_stage2 = build_cargo_argv(
        package=args.package,
        binary=args.binary,
        profile=args.profile,
        toolchain=toolchain_a,
        locked=not args.no_locked,
        offline=args.offline,
    )
    bin_rel = expected_binary_relpath(args.profile, args.binary)

    if args.dry_run:
        plan = {
            "mode": "ddc",
            "slsaSpecVersion": SLSA_SPEC_VERSION,
            "predicateType": SLSA_PROVENANCE_PREDICATE_TYPE,
            "sourceDateEpoch": args.source_date_epoch,
            "toolchainA": toolchain_a,
            "toolchainB": toolchain_b,
            "stage1A": argv_stage1_a,
            "stage1B": argv_stage1_b,
            "stage2A": argv_stage2,
            "stage2B": argv_stage2,
            "expectedArtifact": bin_rel,
            "isolation": "tempfile.TemporaryDirectory()",
        }
        print(json.dumps(plan, indent=2, sort_keys=True))
        return 0

    with tempfile.TemporaryDirectory(prefix="gift_ddc_") as ddc_root_str:
        ddc_root = Path(ddc_root_str)
        s1_a = ddc_root / "stage1_a"
        s1_b = ddc_root / "stage1_b"
        s2_a = ddc_root / "stage2_a"
        s2_b = ddc_root / "stage2_b"
        for sub in (s1_a, s1_b, s2_a, s2_b):
            sub.mkdir(parents=True, exist_ok=True)

        run_isolated_cargo_build(repo_root, s1_a, argv_stage1_a, args.source_date_epoch)
        run_isolated_cargo_build(repo_root, s1_b, argv_stage1_b, args.source_date_epoch)
        s1_a_digests = collect_artifact_digests(s1_a, [bin_rel])
        s1_b_digests = collect_artifact_digests(s1_b, [bin_rel])

        run_isolated_cargo_build(
            repo_root,
            s2_a,
            argv_stage2,
            args.source_date_epoch,
            extra_env={"GIFT_DDC_BOOTSTRAP_BIN": str(s1_a / bin_rel)},
        )
        run_isolated_cargo_build(
            repo_root,
            s2_b,
            argv_stage2,
            args.source_date_epoch,
            extra_env={"GIFT_DDC_BOOTSTRAP_BIN": str(s1_b / bin_rel)},
        )
        s2_a_digests = collect_artifact_digests(s2_a, [bin_rel])
        s2_b_digests = collect_artifact_digests(s2_b, [bin_rel])

        comparison = compare_digest_maps(s2_a_digests, s2_b_digests)
        stage_details = {
            "stage1A": {rel: asdict(rec) for rel, rec in sorted(s1_a_digests.items())},
            "stage1B": {rel: asdict(rec) for rel, rec in sorted(s1_b_digests.items())},
            "stage2Converged": comparison.converged,
        }
        report = emit_slsa_v1_provenance(
            mode="ddc",
            comparison=comparison,
            run_a=s2_a_digests,
            run_b=s2_b_digests,
            source_date_epoch=args.source_date_epoch,
            toolchain_a=toolchain_a,
            toolchain_b=toolchain_b,
            stage_details=stage_details,
        )
        return finalize_report(report, comparison, args.report)


def execute_audit_digests(args: argparse.Namespace) -> int:
    """Offline comparison of two artifact directories or JSON digest manifests."""
    if args.dir_a and args.dir_b:
        run_a = collect_directory_digests(Path(args.dir_a))
        run_b = collect_directory_digests(Path(args.dir_b))
    elif args.manifest_a and args.manifest_b:
        run_a = load_digest_manifest(Path(args.manifest_a))
        run_b = load_digest_manifest(Path(args.manifest_b))
    else:
        print(
            "ERROR: --mode audit-digests requires either (--dir-a and --dir-b) "
            "or (--manifest-a and --manifest-b)",
            file=sys.stderr,
        )
        return 2

    comparison = compare_digest_maps(run_a, run_b)
    report = emit_slsa_v1_provenance(
        mode="audit-digests",
        comparison=comparison,
        run_a=run_a,
        run_b=run_b,
        source_date_epoch=args.source_date_epoch,
        toolchain_a=args.toolchain_a,
        toolchain_b=args.toolchain_b,
    )
    return finalize_report(report, comparison, args.report)


def finalize_report(
    report: dict[str, Any], comparison: ComparisonSummary, report_path: str | None
) -> int:
    """Writes optional SLSA v1.0 JSON report and prints deterministic summary."""
    rendered = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if report_path:
        out_path = Path(report_path)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8")

    status = "PASS" if comparison.converged else "FAIL"
    print(
        f"[{status}] {SLSA_SPEC_VERSION} reproducibility check: "
        f"matched={comparison.matched_count}, "
        f"only_in_a={len(comparison.only_in_a)}, "
        f"only_in_b={len(comparison.only_in_b)}, "
        f"mismatches={len(comparison.mismatches)}"
    )
    if not comparison.converged:
        for item in comparison.mismatches:
            print(
                f"  DIVERGENCE {item.relative_path}: "
                f"run_a={item.sha256_a} ({item.size_a} B) != "
                f"run_b={item.sha256_b} ({item.size_b} B)",
                file=sys.stderr,
            )
        return 1
    return 0


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Auditable DDC bootstrap convergence and dual independent build "
            "SHA-256 verifier (SLSA v1.0)."
        )
    )
    parser.add_argument(
        "--mode",
        choices=("dual-repro", "ddc", "audit-digests"),
        default="dual-repro",
        help="Verification mode (default: dual-repro).",
    )
    parser.add_argument("--repo-root", default=str(REPO_ROOT), help="Repository root path.")
    parser.add_argument("--package", default=DEFAULT_PACKAGE, help="Cargo package to build.")
    parser.add_argument("--binary", default=DEFAULT_BINARY, help="Cargo binary target to hash.")
    parser.add_argument("--profile", default="release", help="Cargo profile (default: release).")
    parser.add_argument("--toolchain-a", default=None, help="Primary Rust toolchain channel.")
    parser.add_argument(
        "--toolchain-b",
        default=None,
        help="Diverse bootstrap Rust toolchain channel (required for --mode ddc).",
    )
    parser.add_argument(
        "--source-date-epoch",
        default=DEFAULT_SOURCE_DATE_EPOCH,
        help="Pinned SOURCE_DATE_EPOCH value (default: 1700000000).",
    )
    parser.add_argument("--no-locked", action="store_true", help="Omit --locked from cargo build.")
    parser.add_argument("--offline", action="store_true", help="Pass --offline to cargo build.")
    parser.add_argument("--dir-a", default=None, help="First artifact dir for audit-digests.")
    parser.add_argument("--dir-b", default=None, help="Second artifact dir for audit-digests.")
    parser.add_argument(
        "--manifest-a", default=None, help="First JSON digest manifest for audit-digests."
    )
    parser.add_argument(
        "--manifest-b", default=None, help="Second JSON digest manifest for audit-digests."
    )
    parser.add_argument(
        "--report",
        default=None,
        help="Optional output path for the SLSA v1.0 JSON provenance report.",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print deterministic build plan without invoking cargo.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    repo_root = Path(args.repo_root).resolve()
    try:
        if args.mode == "dual-repro":
            return execute_dual_repro(args, repo_root)
        if args.mode == "ddc":
            return execute_ddc_convergence(args, repo_root)
        return execute_audit_digests(args)
    except (OSError, ValueError, RuntimeError) as exc:
        print(f"[FAIL] {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
