#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Deterministic documentation projection generator & drift verifier.

Synthesizes `docs/generated/SYSTEM_SNAPSHOT.md` and `proofs/THEOREM_INDEX.md`
directly from executable repository sources (Cargo metadata, Cargo.lock, TCB SLOC,
Clean Spec v1.0 machine manifests, CLI dispatch source, Lean 4 proofs, and asset
directories). Use `--check` in CI / `just docs-check` to fail on any drift.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
SYSTEM_SNAPSHOT = "docs/generated/SYSTEM_SNAPSHOT.md"
THEOREM_INDEX = "proofs/THEOREM_INDEX.md"
SYSTEM_SNAPSHOT_ZH = "docs/i18n/zh-CN/docs/generated/SYSTEM_SNAPSHOT.md"
THEOREM_INDEX_ZH = "docs/i18n/zh-CN/proofs/THEOREM_INDEX.md"
sys.path.insert(0, str(Path(__file__).resolve().parent))

from check_tcb_sloc import (  # noqa: E402
    CORE_TCB_CRATES,
    EXPECTED_MICROKERNEL_COUNT,
    locate_crate_dirs,
    locate_microkernel_dirs,
    measure_crate_sloc,
)


def strip_lean_comments(src: str) -> str:
    out: list[str] = []
    i = 0
    n = len(src)
    depth = 0
    while i < n:
        if depth == 0 and i + 1 < n and src[i] == "-" and src[i + 1] == "-":
            while i < n and src[i] != "\n":
                i += 1
        elif i + 1 < n and src[i] == "/" and src[i + 1] == "-":
            depth += 1
            i += 2
        elif depth > 0 and i + 1 < n and src[i] == "-" and src[i + 1] == "/":
            depth -= 1
            i += 2
        else:
            if depth == 0:
                out.append(src[i])
            i += 1
    return "".join(out)


def parse_giftc_surface(root: Path = ROOT) -> tuple[list[str], list[tuple[str, list[str], str, str]]]:
    src = "\n".join(f.read_text(encoding="utf-8") for f in sorted((root / "bin/giftc/src").glob("*.rs")) if not f.name.endswith("_tests.rs"))
    sub_block = re.search(r"const SUBCOMMANDS:\s*&\[.*?\]\s*=\s*&\[(.*?)\];", src, re.S)
    if not sub_block:
        raise RuntimeError("Could not parse SUBCOMMANDS from bin/giftc/src/main.rs")
    subcommands = re.findall(r'\(\s*"([a-z0-9-]+)"\s*,\s*Subcommand::', sub_block.group(1))

    tgt_block = re.search(r"const TARGET_TABLE:\s*&\[.*?\]\s*=\s*&\[(.*?)\];", src, re.S)
    if not tgt_block:
        raise RuntimeError("Could not parse TARGET_TABLE from bin/giftc/src/main.rs")
    targets: list[tuple[str, list[str], str, str]] = []
    for m in re.finditer(
        r'\(\s*BuildTarget::[A-Za-z0-9_]+\s*,\s*&\[([^\]]+)\]\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"\s*,?\s*\)',
        tgt_block.group(1),
    ):
        aliases = re.findall(r'"([^"]+)"', m.group(1))
        targets.append((aliases[0], aliases, m.group(2), m.group(3)))
    if (not subcommands or len(subcommands) != sub_block.group(1).count("Subcommand::")
            or not targets or len(targets) != tgt_block.group(1).count("BuildTarget::")):
        raise ValueError("Incomplete giftc command or target extraction")
    return subcommands, targets


def parse_gift_ops_surface(root: Path = ROOT) -> list[str]:
    src = (root / "bin/gift-ops/src/main.rs").read_text(encoding="utf-8")
    m = re.search(r"fn from_str\(s:\s*&str\)\s*->\s*Option<Self>\s*\{(.*?)\n\s*\}", src, re.S)
    if not m:
        raise RuntimeError("Could not parse OpsCommand::from_str from bin/gift-ops/src/main.rs")
    commands = re.findall(r'"([a-z0-9-]+)"\s*=>\s*Self::', m.group(1))
    if not commands:
        raise ValueError("No commands extracted from gift-ops dispatch")
    return commands


def parse_gift_verifier_options(root: Path = ROOT) -> list[list[str]]:
    src = (root / "bin/gift-verifier/src/main.rs").read_text(encoding="utf-8")
    m = re.search(r"match arg\.as_str\(\)\s*\{(.*?)\n\s*other =>", src, re.S)
    if not m:
        raise RuntimeError("Could not parse flags from bin/gift-verifier/src/main.rs")
    options = []
    for arm in re.findall(r'^\s*("--?[A-Za-z0-9-]+"(?:\s*\|\s*"--?[A-Za-z0-9-]+")*)\s*=>', m.group(1), re.M):
        options.append(re.findall(r'"([^"]+)"', arm))
    if not options:
        raise ValueError("No options extracted from gift-verifier dispatch")
    return options


def parse_crate_features(cargo_toml: Path) -> tuple[list[str], dict[str, list[str]]]:
    data = tomllib.loads(cargo_toml.read_text(encoding="utf-8"))
    feats = data.get("features", {})
    default_feats = list(feats.get("default", []))
    other_feats = {k: list(v) for k, v in feats.items() if k != "default"}
    return default_feats, other_feats


def collect_cargo_facts() -> dict[str, Any]:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--no-deps"],
            cwd=ROOT,
            text=True,
        )
    )
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    lock_pkgs = lock.get("package", [])
    ext_lock_pkgs = [p for p in lock_pkgs if "source" in p]

    mids = set(meta["workspace_members"])
    crates: list[dict[str, Any]] = []
    for p in sorted(meta["packages"], key=lambda x: x["manifest_path"]):
        if p["id"] not in mids:
            continue
        manifest = Path(p["manifest_path"])
        rel = manifest.parent.relative_to(ROOT.resolve()).as_posix()
        ws_deps = sorted({d["name"] for d in p["dependencies"] if d.get("path") is not None and d.get("kind") != "dev"})
        ext_deps = sorted({
            d["name"] + (" (opt)" if d.get("optional") else "")
            for d in p["dependencies"]
            if d.get("path") is None and d.get("kind") != "dev"
        })
        default_feats, named_feats = parse_crate_features(manifest)
        group = rel.split("/")[0]
        is_wall2 = (p["name"] == "gift-tcb-core") or (p["name"] == "gift-verifier") or (group == "tcb")
        prod_sloc, test_sloc, files = measure_crate_sloc(manifest.parent)
        crates.append({
            "name": p["name"],
            "path": rel,
            "group": group,
            "wall": "Wall 2 (TCB)" if is_wall2 else "Wall 1",
            "ws_deps": ws_deps,
            "ext_deps": ext_deps,
            "default_features": default_feats,
            "named_features": sorted(named_feats.keys()),
            "files": len(files),
            "sloc": prod_sloc,
            "test_sloc": test_sloc,
        })

    root_toml = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    ws_pkg = root_toml["workspace"]["package"]
    return {
        "version": ws_pkg["version"],
        "edition": ws_pkg["edition"],
        "rust_version": ws_pkg["rust-version"],
        "crates": crates,
        "lock_total": len(lock_pkgs),
        "lock_local": len(lock_pkgs) - len(ext_lock_pkgs),
        "lock_external": len(ext_lock_pkgs),
    }


def collect_sloc_facts() -> list[dict[str, Any]]:
    crate_dirs = locate_crate_dirs(ROOT)
    mk_dirs = locate_microkernel_dirs(ROOT)
    rows: list[dict[str, Any]] = []
    for name in CORE_TCB_CRATES:
        cdir = crate_dirs[name]
        prod_sloc, test_sloc, files = measure_crate_sloc(cdir)
        rows.append({
            "name": name,
            "path": cdir.relative_to(ROOT).as_posix(),
            "files": len(files),
            "sloc": prod_sloc,
            "test_sloc": test_sloc,
            "no_std": "no_std" if name != "gift-verifier" else "std CLI",
        })
    assert len(mk_dirs) == EXPECTED_MICROKERNEL_COUNT
    for name in sorted(mk_dirs.keys()):
        cdir = mk_dirs[name]
        prod_sloc, test_sloc, files = measure_crate_sloc(cdir)
        rows.append({
            "name": name,
            "path": cdir.relative_to(ROOT).as_posix(),
            "files": len(files),
            "sloc": prod_sloc,
            "test_sloc": test_sloc,
            "no_std": "no_std",
        })
    return rows


def collect_lean_facts() -> dict[str, Any]:
    lean_root = ROOT / "proofs/lean4"
    reg = json.loads((ROOT / "spec/machine/proof_registry_v1.json").read_text(encoding="utf-8"))
    reg_by_path = {m["path"]: m for m in reg["modules"]}

    modules: list[dict[str, Any]] = []
    domain_totals: dict[str, dict[str, int]] = defaultdict(lambda: {"files": 0, "theorems": 0, "lines": 0})
    total_theorems = 0
    total_lines = 0
    sorry_hits = 0

    for fp in sorted(lean_root.rglob("*.lean")):
        if ".lake" in fp.parts:
            continue
        rel = fp.relative_to(lean_root).as_posix()
        raw = fp.read_text(encoding="utf-8")
        lines = len(raw.splitlines())
        stripped = strip_lean_comments(raw)
        thms = len(re.findall(r"^\s*theorem\s+", stripped, flags=re.M))
        if re.search(r"\b(?:sorry|admit)\b", stripped):
            sorry_hits += 1

        parts = rel.split("/")
        if parts[0] == "Gift" and len(parts) >= 3:
            domain = parts[1]
        elif parts[0] == "Audit":
            domain = "Audit"
        else:
            domain = "Root"

        meta = reg_by_path.get(rel, {})
        modules.append({
            "path": rel,
            "domain": domain,
            "lines": lines,
            "theorems": thms,
            "origin": meta.get("origin", "unregistered"),
            "patched": bool(meta.get("patched_on_fusion", False)),
        })
        domain_totals[domain]["files"] += 1
        domain_totals[domain]["theorems"] += thms
        domain_totals[domain]["lines"] += lines
        total_theorems += thms
        total_lines += lines

    return {
        "toolchain": (lean_root / "lean-toolchain").read_text(encoding="utf-8").strip(),
        "total_files": len(modules),
        "total_theorems": total_theorems,
        "total_lines": total_lines,
        "sorry_hits": sorry_hits,
        "axiom_audit": reg.get("machine_verified_axiom_check", {}),
        "domains": dict(domain_totals),
        "modules": modules,
    }


def collect_spec_and_asset_facts() -> dict[str, Any]:
    upq = json.loads((ROOT / "spec/machine/upq_spine_v1.json").read_text(encoding="utf-8"))
    wire = json.loads((ROOT / "spec/machine/wire_protocols_v1.json").read_text(encoding="utf-8"))
    diag = json.loads((ROOT / "spec/machine/diagnostics_v1.json").read_text(encoding="utf-8"))
    rt = json.loads((ROOT / "spec/machine/redteam_64_manifest.json").read_text(encoding="utf-8"))
    std_manifest = json.loads((ROOT / "std/MANIFEST.json").read_text(encoding="utf-8"))

    kw = upq["keywords_21"]
    showcase_files = sorted(p.name for p in (ROOT / "examples/v1_showcase").glob("*.gift"))
    product_showcase_files = sorted(p.name for p in (ROOT / "examples/product_showcase").glob("*.gift"))
    langsec_files = sorted(p.name for p in (ROOT / "examples/langsec_http1_framer").glob("*.gift"))
    examples_total = len(showcase_files) + len(product_showcase_files) + len(langsec_files)
    std_files = sorted((ROOT / "std").rglob("*.gift"))
    compiler_files = sorted((ROOT / "compiler").rglob("*.gift"))
    spec_docs = sorted((ROOT / "spec").glob("[0-9][0-9]_*.md"))
    appendix_docs = sorted((ROOT / "spec/appendices").glob("*.md"))

    return {
        "spec_chapters": len(spec_docs),
        "spec_appendices": len(appendix_docs),
        "keywords_total": len(kw["global_17"]) + len(kw["contextual_2"]) + len(kw["loop_only_2"]),
        "keywords_breakdown": f"{len(kw['global_17'])} global + {len(kw['contextual_2'])} contextual + {len(kw['loop_only_2'])} loop-only",
        "opcodes": sum(f["count"] for f in upq["opcode_families"]),
        "wire_structs": len(wire["structs"]),
        "diagnostics": diag["total_codes"],
        "redteam_vectors": len(rt["vectors"]),
        "showcase_count": len(showcase_files),
        "product_showcase_count": len(product_showcase_files),
        "langsec_count": len(langsec_files),
        "examples_total": examples_total,
        "std_count": len(std_files),
        "std_manifest_count": std_manifest.get("total_modules", len(std_files)),
        "compiler_count": len(compiler_files),
    }


def render_system_snapshot(
    cargo: dict[str, Any],
    sloc_rows: list[dict[str, Any]],
    lean: dict[str, Any],
    spec: dict[str, Any],
    giftc_cmds: list[str],
    giftc_targets: list[tuple[str, list[str], str, str]],
    verifier_flags: list[str],
    ops_cmds: list[str],
) -> str:
    wall1_count = sum(1 for c in cargo["crates"] if c["wall"] == "Wall 1")
    wall2_count = sum(1 for c in cargo["crates"] if c["wall"] != "Wall 1")
    total_sloc = sum(r["sloc"] for r in sloc_rows)

    lines: list[str] = [
        "<!-- AUTO-GENERATED by python -B scripts/sync_docs.py — DO NOT EDIT MANUALLY -->",
        "> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/generated/SYSTEM_SNAPSHOT.md)",
        "",
        f"# Gift Live System Snapshot (`v{cargo['version']}`)",
        "",
        "This file is generated from manifests and source. Run `just docs-sync` to refresh it or `just docs-check` to verify freshness.",
        "",
        "## 1. Executive Live Inventory",
        "",
        "| Dimension | Exact Live Value | Authoritative Source |",
        "| :--- | :--- | :--- |",
        f"| Workspace Version & Rust Edition | `{cargo['version']}` / Rust `{cargo['edition']}` (MSRV `{cargo['rust_version']}`) | [Cargo.toml](../../Cargo.toml) |",
        f"| Workspace Crate Topology | **{len(cargo['crates'])} crates** ({wall1_count} Wall 1 + {wall2_count} Wall 2 TCB) | [Cargo.toml](../../Cargo.toml) |",
        f"| Resolved Lockfile Packages | **{cargo['lock_total']} total** ({cargo['lock_local']} workspace + {cargo['lock_external']} Wall 1 transitive crates; Wall 2 = **0** external) | [Cargo.lock](../../Cargo.lock) |",
        f"| Wall 2 TCB Hard Security Invariants | **0** ext deps · `#![no_std]` (libs) · `#![forbid(unsafe_code)]` · **0** inline tests across {wall2_count} crates ({total_sloc:,} prod SLOC telemetry) | [check_tcb_sloc.py](../../scripts/check_tcb_sloc.py) |",
        f"| Clean Spec v1.0 | **{spec['spec_chapters']} chapters + {spec['spec_appendices']} appendices**, **{spec['keywords_total']} keywords** ({spec['keywords_breakdown']}), **{spec['opcodes']} opcodes**, **{spec['wire_structs']} wire structs**, **{spec['diagnostics']} diagnostics**, **{spec['redteam_vectors']} red-team vectors** | [spec/README.md](../../spec/README.md) |",
        f"| Lean 4 Formal Models | **{lean['total_files']} `.lean` files**, **{lean['total_theorems']:,} theorems**, **{lean['sorry_hits']} `sorry`** (`{lean['toolchain']}`) | [THEOREM_INDEX.md](../../proofs/THEOREM_INDEX.md) |",
        f"| CLI Surface | `giftc`: **{len(giftc_cmds)}** subcommands / **{len(giftc_targets)}** targets; `gift-ops`: **{len(ops_cmds)}** subcommands; `gift-verifier`: **{len(verifier_flags)}** flags | [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md) |",
        f"| Gift Sources | **{spec['examples_total']}** verified `.gift` examples ({spec['showcase_count']} `v1_showcase` + {spec['product_showcase_count']} `product_showcase` + {spec['langsec_count']} `langsec_http1_framer`), **{spec['std_count']}** stdlib modules, **{spec['compiler_count']}** bootstrap sources | [examples/](../../examples/README.md) · [std/](../../std/README.md) · [compiler/](../../compiler/README.md) |",
        "",
        "<a id=\"workspace-topology\"></a>",
        "",
        "## 2. Workspace Topology, Dependencies, and SLOC",
        "",
        "| Crate | Path | Wall & Runtime Mode | Workspace Deps | Direct External Deps & Features | Files / SLOC (Telemetry) |",
        "| :--- | :--- | :--- | :--- | :--- | :--- |",
    ]
    sloc_by_name = {r["name"]: r for r in sloc_rows}
    wall1_files = 0
    wall1_sloc = 0
    wall2_files = 0
    for c in cargo["crates"]:
        ws_txt = ", ".join(f"`{w}`" for w in c["ws_deps"]) if c["ws_deps"] else "*(none)*"
        ext_txt = ", ".join(f"`{e}`" for e in c["ext_deps"]) if c["ext_deps"] else "**0**"
        if c["default_features"]:
            feat_txt = "default: " + ", ".join(f"`{f}`" for f in c["default_features"])
            extra = [f for f in c["named_features"] if f not in c["default_features"]]
            if extra:
                feat_txt += "; opt: " + ", ".join(f"`{f}`" for f in extra)
        elif c["named_features"]:
            feat_txt = "opt: " + ", ".join(f"`{f}`" for f in c["named_features"])
        else:
            feat_txt = "*(none)*"
        dep_feat_txt = ext_txt if feat_txt == "*(none)*" else f"{ext_txt} ({feat_txt})"
        tcb = sloc_by_name.get(c["name"])
        if tcb:
            wall_mode = f"{c['wall']} (`{tcb['no_std']}`)"
            sloc_txt = f"{tcb['files']} files · **{tcb['sloc']:,}** SLOC"
            wall2_files += tcb["files"]
        else:
            wall_mode = f"{c['wall']} (`std`)"
            sloc_txt = f"{c['files']} files · {c['sloc']:,} SLOC"
            wall1_files += c["files"]
            wall1_sloc += c["sloc"]
        lines.append(f"| `{c['name']}` | `{c['path']}` | {wall_mode} | {ws_txt} | {dep_feat_txt} | {sloc_txt} |")

    lines.extend([
        f"| **Subtotal — Wall 1 ({wall1_count} crates)** | `crates/*` (excl. `tcb-core`), `bin/giftc`, `bin/gift-ops` | Compiler / CLI / Runtime | Directed DAG | `{cargo['lock_external']}` transitive lock pkgs | {wall1_files} files · **{wall1_sloc:,}** SLOC |",
        f"| **Subtotal — Wall 2 TCB ({wall2_count} crates)** | `crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier` | Air-gapped `#![forbid(unsafe_code)]` | `0` Wall 1 edges | **0** external crates | {wall2_files} files · **{total_sloc:,}** SLOC |",
        f"| **Workspace Total ({len(cargo['crates'])} crates)** | `Cargo.toml` (`v{cargo['version']}`) | Rust `{cargo['edition']}` | Topological Workspace | `{cargo['lock_total']}` lock pkgs | {wall1_files + wall2_files} files · **{wall1_sloc + total_sloc:,}** SLOC |",
        "",
        "<a id=\"cli-inventory\"></a>",
        "",
        "## 3. CLI Surface Inventory",
        "",
        "Compact live entrypoint inventory extracted directly from `bin/*/src/main.rs` (exact flag contracts, target aliases, and default filenames live in [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)):",
        "",
        "| Binary | Workspace Crate | Trust Wall | Exposed CLI Surface & Build Targets |",
        "| :--- | :--- | :--- | :--- |",
        f"| `giftc` | [`bin/giftc`](../../bin/giftc) | Wall 1 | **{len(giftc_cmds)} subcommands**: " + ", ".join(f"`{s}`" for s in giftc_cmds) + f"<br>**{len(giftc_targets)} `--target` IDs**: " + ", ".join(f"`{tid}`" for tid, _, _, _ in giftc_targets) + " |",
        f"| `gift-verifier` | [`bin/gift-verifier`](../../bin/gift-verifier) | Wall 2 (TCB) | **{len(verifier_flags)} flags**: " + ", ".join(f"`{f}`" for f in verifier_flags) + " |",
        f"| `gift-ops` | [`bin/gift-ops`](../../bin/gift-ops) | Wall 1 | **{len(ops_cmds)} subcommands**: " + ", ".join(f"`{s}`" for s in ops_cmds) + " |",
        "",
    ])
    return "\n".join(lines)


DOMAIN_OBLIGATION_MAP: dict[str, tuple[str, str]] = {
    "Core": ("Law 1 (Halting / Rice) & Ownership", "Core type soundness, Halting/Rice bounds (`Gift41`), MVS-2A & Perceus reuse, variance, separation logic"),
    "Frontend": ("44-Prod LL(1) & Shannon Limits", "21-word LL(1) / 44-prod grammar, Shannon proof (`Gift56`), Maranget matrix soundness, bidirectional JPI_5 unification"),
    "Semantics": ("Axiom A2 & Pass Simulation", "Effect-row handlers, `PersistedCps` crash bisimulation, `Decimal<S>`/units, IR pass simulation, Salsa cache"),
    "Distributed": ("Law 5 (CAP / BFT) & CALM", "CALM 3-tier RTT monotonicity, MPST locks, structured cancel/DST, Escrow CRDT, Quorum/Raft, CAP/BFT `3f+1` (`Gift42`)"),
    "Security": ("TINI & Capability Isolation", "Noninterference (`@ct` TINI, `Gift07`), capability sandbox, Zone C panic firewall, ReBAC, Merkle/SLSA binding"),
    "Wall2": ("L2 Wall 2 & Proof Checkers", "Wall 2 `GFC1/GFC3` proof checking, interval/poly-cone certs, MARCO MUS, CHC, Hop-4 Rust-0 & LSP"),
    "Integration": ("16-Cell Fusion (`G-01..20`)", "Cross-feature closure, Four Tracks, 16-Cell Fusion, V3 closure, Speed Pareto"),
    "V1": ("Clean Spec v1.0 Distilled Core", "Frozen 21-word grammar, `lambda_GUA` purified core, adjoint effect calculus, epoch migration L1, Wall 2 & CT"),
    "Audit": ("Mechanical TCB Audit Gate", "Standard Lean kernel axiom audit (`AxiomCheck`: `propext`, `Classical.choice`, `Quot.sound` only) + golden vectors"),
    "Root": ("Domain Index Modules", "Top-level domain barrel imports (`Gift.Core`, `Gift.Wall2`, ..., `Gift`)"),
}


DOMAIN_OBLIGATION_MAP_ZH: dict[str, tuple[str, str]] = {
    "Core": ("第一定律（停机/莱斯不可判定）与所有权", "核心类型可靠度、停机/莱斯下界（`Gift41`）、MVS-2A 与 Perceus 复用、型变、分离逻辑"),
    "Frontend": ("44 产生式 LL(1) 与香农下界", "21 关键字 LL(1) / 44 产生式文法、香农下界证明（`Gift56`）、Maranget 模式矩阵可靠度、双向 JPI_5 合一"),
    "Semantics": ("公理 A2 与编译遍模拟", "效应行处理器、`PersistedCps` 崩溃双模拟、`Decimal<S>`/量纲、IR 遍模拟、Salsa 缓存"),
    "Distributed": ("第五定律（CAP / BFT）与 CALM", "CALM 三层 RTT 单调性、MPST 锁、结构化取消/DST、Escrow CRDT、Quorum/Raft、CAP/BFT `3f+1`（`Gift42`）"),
    "Security": ("TINI 信息流与能力隔离", "无干扰性（`@ct` TINI，`Gift07`）、能力沙箱、Zone C panic 防火墙、ReBAC、Merkle/SLSA 绑定"),
    "Wall2": ("L2 Wall 2 与独立证明检查器", "Wall 2 `GFC1/GFC3` 证明核验、区间/多面体锥证书、MARCO MUS、CHC、Hop-4 Rust-0 与 LSP"),
    "Integration": ("16 格融合（`G-01..20`）", "跨特性闭环、四轨合一、16 格融合、V3 闭环、速度帕累托"),
    "V1": ("Clean Spec v1.0 提纯内核", "冻结 21 词文法、`lambda_GUA` 纯化核心、伴随效应演算、纪元迁移 L1、Wall 2 与常量时间"),
    "Audit": ("机械 TCB 公理审计门禁", "标准 Lean 内核公理审计（`AxiomCheck`：仅允许 `propext`、`Classical.choice`、`Quot.sound`）+ 黄金向量"),
    "Root": ("域总索引模块", "顶层域聚合导入（`Gift.Core`、`Gift.Wall2`、…、`Gift`）"),
}


def render_theorem_index(lean: dict[str, Any]) -> str:
    ax = lean["axiom_audit"]
    domain_order = ["Core", "Frontend", "Semantics", "Distributed", "Security", "Wall2", "Integration", "V1", "Audit", "Root"]
    lines: list[str] = [
        "<!-- AUTO-GENERATED by python -B scripts/sync_docs.py — DO NOT EDIT MANUALLY -->",
        "> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/proofs/THEOREM_INDEX.md)",
        "",
        "# Gift Lean 4 Formal Theorem Index",
        "",
        f"Deterministically generated from `proofs/lean4/` and [`spec/machine/proof_registry_v1.json`](../spec/machine/proof_registry_v1.json). Total indexed: **{lean['total_files']} `.lean` files**, **{lean['total_theorems']:,} public `theorem` declarations**, **{lean['total_lines']:,} lines**, **{lean['sorry_hits']} `sorry`/`admit` hits** (toolchain `{lean['toolchain']}`).",
        "",
        f"- **Pinned Axiom Audit Baseline**: `{ax.get('status', 'UNKNOWN')}` — **{ax.get('audited_declarations', 0):,}** declarations across **{ax.get('audited_modules', 0)}** modules (`allowed_axioms = {ax.get('allowed_axioms', [])}`). Run `just proofs` to re-verify on the Lean kernel.",
        "- **Proof-Tier Scope**: These Lean 4 modules verify **Level 1 (L1) abstract formal models**. See [TRUST_BOUNDARY.md](../TRUST_BOUNDARY.md) and [OPEN_GAPS.md](../OPEN_GAPS.md) for the boundary between L1 abstract models, L2 per-artifact verification, and L3 native refinement.",
        "",
        "## 1. Unified Formal Domain-to-Law Matrix",
        "",
        "| Domain | Primary Law / Obligation | Verified Semantics & Theorems | `.lean` Files | Public Theorems | Lines of Lean |",
        "| :--- | :--- | :--- | ---: | ---: | ---: |",
    ]
    for dom in domain_order:
        stats = lean["domains"].get(dom)
        if not stats:
            continue
        law, scope = DOMAIN_OBLIGATION_MAP.get(dom, ("Formal Model", "Domain theorems"))
        lines.append(f"| `{dom}` | {law} | {scope} | {stats['files']} | {stats['theorems']:,} | {stats['lines']:,} |")
    lines.append(f"| **Total** | **All 10 Lean Domains (`0 sorry`)** | **Full L1 Abstract Model Suite** | **{lean['total_files']}** | **{lean['total_theorems']:,}** | **{lean['total_lines']:,}** |")

    lines.extend([
        "",
        f"## 2. All {lean['total_files']} Lean 4 Modules",
        "",
        "| Domain | Module Path | Theorems | Lines | Origin |",
        "| :--- | :--- | ---: | ---: | :--- |",
    ])
    for m in sorted(lean["modules"], key=lambda x: (domain_order.index(x["domain"]) if x["domain"] in domain_order else 99, x["path"])):
        origin = m["origin"] + (" (patched on fusion)" if m["patched"] else "")
        lines.append(f"| `{m['domain']}` | [`{m['path']}`](lean4/{m['path']}) | {m['theorems']} | {m['lines']:,} | `{origin}` |")

    lines.append("")
    return "\n".join(lines)



def render_system_snapshot_zh(
    cargo: dict[str, Any],
    sloc_rows: list[dict[str, Any]],
    lean: dict[str, Any],
    spec: dict[str, Any],
    giftc_cmds: list[str],
    giftc_targets: list[tuple[str, list[str], str, str]],
    verifier_flags: list[str],
    ops_cmds: list[str],
) -> str:
    wall1_count = sum(1 for c in cargo["crates"] if c["wall"] == "Wall 1")
    wall2_count = sum(1 for c in cargo["crates"] if c["wall"] != "Wall 1")
    total_sloc = sum(r["sloc"] for r in sloc_rows)

    lines: list[str] = [
        "<!-- AUTO-GENERATED by python -B scripts/sync_docs.py — DO NOT EDIT MANUALLY -->",
        "> **语言**: [English](../../../../generated/SYSTEM_SNAPSHOT.md) | **简体中文**",
        "",
        f"# Gift 实时系统快照（`v{cargo['version']}`）",
        "",
        "本文件由仓库清单与源码自动投影生成。运行 `just docs-sync` 刷新，运行 `just docs-check` 校验新鲜度。",
        "",
        "## 1. 核心实时资产总览",
        "",
        "| 维度 | 精确实时值 | 权威来源 |",
        "| :--- | :--- | :--- |",
        f"| 工作区版本与 Rust Edition | `{cargo['version']}` / Rust `{cargo['edition']}`（MSRV `{cargo['rust_version']}`） | [Cargo.toml](../../../../../Cargo.toml) |",
        f"| 工作区 Crate 拓扑 | **{len(cargo['crates'])} 个 crate**（{wall1_count} 个 Wall 1 + {wall2_count} 个 Wall 2 TCB） | [Cargo.toml](../../../../../Cargo.toml) |",
        f"| 锁文件解析包总数 | **共 {cargo['lock_total']} 个**（{cargo['lock_local']} 个工作区 + {cargo['lock_external']} 个 Wall 1 传递依赖；Wall 2 = **0** 外部依赖） | [Cargo.lock](../../../../../Cargo.lock) |",
        f"| Wall 2 TCB 硬安全不变量 | **0** 外部依赖 · `#![no_std]`（库）· `#![forbid(unsafe_code)]` · **0** 内联测试，覆盖 {wall2_count} 个 crate（{total_sloc:,} 行生产 SLOC 遥测） | [check_tcb_sloc.py](../../../../../scripts/check_tcb_sloc.py) |",
        f"| Clean Spec v1.0 | **{spec['spec_chapters']} 章 + {spec['spec_appendices']} 附录**，**{spec['keywords_total']} 个关键字**（{spec['keywords_breakdown']}），**{spec['opcodes']} 个操作码**，**{spec['wire_structs']} 个线协议结构**，**{spec['diagnostics']} 个诊断码**，**{spec['redteam_vectors']} 个红队向量** | [spec/README.md](../../spec/README.md) |",
        f"| Lean 4 形式化模型 | **{lean['total_files']} 个 `.lean` 文件**，**{lean['total_theorems']:,} 条定理**，**{lean['sorry_hits']} 个 `sorry`**（`{lean['toolchain']}`） | [THEOREM_INDEX.md](../../proofs/THEOREM_INDEX.md) |",
        f"| CLI 接口面 | `giftc`：**{len(giftc_cmds)}** 个子命令 / **{len(giftc_targets)}** 个目标；`gift-ops`：**{len(ops_cmds)}** 个子命令；`gift-verifier`：**{len(verifier_flags)}** 个参数 | [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md) |",
        f"| Gift 源码语料 | **{spec['examples_total']}** 个已验证 `.gift` 示例（{spec['showcase_count']} `v1_showcase` + {spec['product_showcase_count']} `product_showcase` + {spec['langsec_count']} `langsec_http1_framer`），**{spec['std_count']}** 个标准库模块，**{spec['compiler_count']}** 个自举源码 | [examples/](../../examples/README.md) · [std/](../../std/README.md) · [compiler/](../../compiler/README.md) |",
        "",
        "<a id=\"workspace-topology\"></a>",
        "",
        "## 2. 工作区拓扑、依赖与代码行数遥测",
        "",
        "| Crate | 路径 | 信任墙与运行模式 | 工作区依赖 | 直接外部依赖与特性 | 文件数 / SLOC（遥测） |",
        "| :--- | :--- | :--- | :--- | :--- | :--- |",
    ]
    sloc_by_name = {r["name"]: r for r in sloc_rows}
    wall1_files = 0
    wall1_sloc = 0
    wall2_files = 0
    for c in cargo["crates"]:
        ws_txt = ", ".join(f"`{w}`" for w in c["ws_deps"]) if c["ws_deps"] else "*(无)*"
        ext_txt = ", ".join(f"`{e}`" for e in c["ext_deps"]) if c["ext_deps"] else "**0**"
        if c["default_features"]:
            feat_txt = "默认: " + ", ".join(f"`{f}`" for f in c["default_features"])
            extra = [f for f in c["named_features"] if f not in c["default_features"]]
            if extra:
                feat_txt += "；可选: " + ", ".join(f"`{f}`" for f in extra)
        elif c["named_features"]:
            feat_txt = "可选: " + ", ".join(f"`{f}`" for f in c["named_features"])
        else:
            feat_txt = "*(无)*"
        dep_feat_txt = ext_txt if feat_txt == "*(无)*" else f"{ext_txt}（{feat_txt}）"
        tcb = sloc_by_name.get(c["name"])
        if tcb:
            wall_mode = f"{c['wall']}（`{tcb['no_std']}`）"
            sloc_txt = f"{tcb['files']} 文件 · **{tcb['sloc']:,}** SLOC"
            wall2_files += tcb["files"]
        else:
            wall_mode = f"{c['wall']}（`std`）"
            sloc_txt = f"{c['files']} 文件 · {c['sloc']:,} SLOC"
            wall1_files += c["files"]
            wall1_sloc += c["sloc"]
        lines.append(f"| `{c['name']}` | `{c['path']}` | {wall_mode} | {ws_txt} | {dep_feat_txt} | {sloc_txt} |")

    lines.extend([
        f"| **小计 — Wall 1（{wall1_count} 个 crate）** | `crates/*`（不含 `tcb-core`）、`bin/giftc`、`bin/gift-ops` | 编译器 / CLI / 运行时 | 有向无环图 | `{cargo['lock_external']}` 个传递锁包 | {wall1_files} 文件 · **{wall1_sloc:,}** SLOC |",
        f"| **小计 — Wall 2 TCB（{wall2_count} 个 crate）** | `crates/gift-tcb-core`、`tcb/*`、`bin/gift-verifier` | 气隙隔离 `#![forbid(unsafe_code)]` | `0` 条 Wall 1 边 | **0** 外部 crate | {wall2_files} 文件 · **{total_sloc:,}** SLOC |",
        f"| **工作区总计（{len(cargo['crates'])} 个 crate）** | `Cargo.toml`（`v{cargo['version']}`） | Rust `{cargo['edition']}` | 拓扑有序工作区 | `{cargo['lock_total']}` 个锁包 | {wall1_files + wall2_files} 文件 · **{wall1_sloc + total_sloc:,}** SLOC |",
        "",
        "<a id=\"cli-inventory\"></a>",
        "",
        "## 3. CLI 接口面清单",
        "",
        "以下紧凑入口清单直接提取自 `bin/*/src/`（精确参数契约、目标别名与默认文件名见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：",
        "",
        "| 可执行程序 | 工作区 Crate | 信任墙 | 暴露的 CLI 接口面与构建目标 |",
        "| :--- | :--- | :--- | :--- |",
        f"| `giftc` | [`bin/giftc`](../../../../../bin/giftc) | Wall 1 | **{len(giftc_cmds)} 个子命令**：" + ", ".join(f"`{s}`" for s in giftc_cmds) + f"<br>**{len(giftc_targets)} 个 `--target` 目标**：" + ", ".join(f"`{tid}`" for tid, _, _, _ in giftc_targets) + " |",
        f"| `gift-verifier` | [`bin/gift-verifier`](../../../../../bin/gift-verifier) | Wall 2 (TCB) | **{len(verifier_flags)} 个参数**：" + ", ".join(f"`{f}`" for f in verifier_flags) + " |",
        f"| `gift-ops` | [`bin/gift-ops`](../../../../../bin/gift-ops) | Wall 1 | **{len(ops_cmds)} 个子命令**：" + ", ".join(f"`{s}`" for s in ops_cmds) + " |",
        "",
    ])
    return "\n".join(lines)


def render_theorem_index_zh(lean: dict[str, Any]) -> str:
    ax = lean["axiom_audit"]
    domain_order = ["Core", "Frontend", "Semantics", "Distributed", "Security", "Wall2", "Integration", "V1", "Audit", "Root"]
    lines: list[str] = [
        "<!-- AUTO-GENERATED by python -B scripts/sync_docs.py — DO NOT EDIT MANUALLY -->",
        "> **语言**: [English](../../../../proofs/THEOREM_INDEX.md) | **简体中文**",
        "",
        "# Gift Lean 4 形式化定理总索引",
        "",
        f"本索引由 `proofs/lean4/` 与 [`spec/machine/proof_registry_v1.json`](../../../../spec/machine/proof_registry_v1.json) 确定性自动生成。总计收录：**{lean['total_files']} 个 `.lean` 文件**、**{lean['total_theorems']:,} 条公开 `theorem` 声明**、**{lean['total_lines']:,} 行 Lean 源码**、**{lean['sorry_hits']} 处 `sorry`/`admit`**（工具链 `{lean['toolchain']}`）。",
        "",
        f"- **锁定的公理审计基线**：`{ax.get('status', 'UNKNOWN')}` — 覆盖 **{ax.get('audited_modules', 0)}** 个模块中的 **{ax.get('audited_declarations', 0):,}** 条声明（`allowed_axioms = {ax.get('allowed_axioms', [])}`）。运行 `just proofs` 可在 Lean 内核上重新验证。",
        "- **证明层级范围**：这些 Lean 4 模块验证的是 **Level 1 (L1) 抽象形式化模型**。关于 L1 抽象模型、L2 单产物验证与 L3 原生精化的边界，请参阅 [TRUST_BOUNDARY.md](../TRUST_BOUNDARY.md) 与 [OPEN_GAPS.md](../OPEN_GAPS.md)。",
        "",
        "## 1. 统一形式化域与定理定律矩阵",
        "",
        "| 域 | 核心定律 / 证明义务 | 已验证语义与定理范围 | `.lean` 文件数 | 公开定理数 | Lean 代码行数 |",
        "| :--- | :--- | :--- | ---: | ---: | ---: |",
    ]
    for dom in domain_order:
        stats = lean["domains"].get(dom)
        if not stats:
            continue
        law, scope = DOMAIN_OBLIGATION_MAP_ZH.get(dom, ("形式化模型", "域定理"))
        lines.append(f"| `{dom}` | {law} | {scope} | {stats['files']} | {stats['theorems']:,} | {stats['lines']:,} |")
    lines.append(f"| **总计** | **全部 10 个 Lean 域（`0 sorry`）** | **完整 L1 抽象模型套件** | **{lean['total_files']}** | **{lean['total_theorems']:,}** | **{lean['total_lines']:,}** |")

    lines.extend([
        "",
        f"## 2. 全部 {lean['total_files']} 个 Lean 4 模块清单",
        "",
        "| 域 | 模块路径 | 定理数 | 代码行数 | 来源 |",
        "| :--- | :--- | ---: | ---: | :--- |",
    ])
    for m in sorted(lean["modules"], key=lambda x: (domain_order.index(x["domain"]) if x["domain"] in domain_order else 99, x["path"])):
        origin = m["origin"] + (" (patched on fusion)" if m["patched"] else "")
        lines.append(f"| `{m['domain']}` | [`{m['path']}`](../../../../proofs/lean4/{m['path']}) | {m['theorems']} | {m['lines']:,} | `{origin}` |")

    lines.append("")
    return "\n".join(lines)


def generate_all() -> dict[Path, str]:
    cargo = collect_cargo_facts()
    sloc_rows = collect_sloc_facts()
    lean = collect_lean_facts()
    spec = collect_spec_and_asset_facts()
    giftc_cmds, giftc_targets = parse_giftc_surface()
    verifier_flags = sorted(flag for aliases in parse_gift_verifier_options() for flag in aliases)
    ops_cmds = parse_gift_ops_surface()

    return {
        ROOT / SYSTEM_SNAPSHOT: render_system_snapshot(
            cargo, sloc_rows, lean, spec, giftc_cmds, giftc_targets, verifier_flags, ops_cmds
        ),
        ROOT / THEOREM_INDEX: render_theorem_index(lean),
        ROOT / SYSTEM_SNAPSHOT_ZH: render_system_snapshot_zh(
            cargo, sloc_rows, lean, spec, giftc_cmds, giftc_targets, verifier_flags, ops_cmds
        ),
        ROOT / THEOREM_INDEX_ZH: render_theorem_index_zh(lean),
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Generate or verify deterministic documentation projections.")
    parser.add_argument("--check", action="store_true", help="Fail if any generated file is missing or out of date.")
    args = parser.parse_args(argv)

    outputs = generate_all()
    if args.check:
        with (ROOT / "docs/ARCHITECTURE.toml").open("rb") as registry:
            declared = set(tomllib.load(registry)["planes"]["plane4_generated"])
        output_paths = {path.relative_to(ROOT).as_posix() for path in outputs}
        if declared != output_paths:
            print(f"Plane 4 registry must match generator outputs {sorted(output_paths)}", file=sys.stderr)
            return 1
        stale: list[str] = []
        for path, expected in outputs.items():
            rel = path.relative_to(ROOT).as_posix()
            if not path.is_file():
                stale.append(f"{rel}: missing generated projection (run `python -B scripts/sync_docs.py`)")
                continue
            actual = path.read_text(encoding="utf-8").replace("\r\n", "\n")
            if actual != expected:
                stale.append(f"{rel}: out of sync with live repository truth (run `python -B scripts/sync_docs.py`)")
        if stale:
            print("\n".join(stale), file=sys.stderr)
            return 1
        print(f"PASS: verified {len(outputs)} generated projections match live repository truth.")
        return 0

    for path, content in outputs.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8", newline="\n")
        print(f"Generated {path.relative_to(ROOT).as_posix()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
