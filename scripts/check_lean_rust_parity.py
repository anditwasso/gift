#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""7-Axis Deep Lean 4 <-> Rust <-> Spec Parity Verifier.

Zero-dependency stdlib-only checker verifying all 7 cross-stack parity axes:
  Axis 1: Surface syntax constants (22 keywords, 150 LL(1) productions) across
          `docs/spec/ref/tokens.json`, `docs/spec/ref/grammar.ebnf`, and Lean `Frontend/`.
  Axis 2: `GFC1 v2` 22 opcodes (0x01..0x09, 0x0A..0x0B, 0x10..0x19, 0xFF; 0x00 fail-closed)
          across `crates/gift-verifier/src/`, `docs/spec/ref/wire_formats.schema.json`,
          and Lean `Wall2/`.
  Axis 3: 22 crypto domains (12 SHA-256 + 10 BLAKE3, including `GFTSPAN2` Domain 18)
          across `crates/gift-codec/src/`, `crates/gift-verifier/src/`, and
          `docs/spec/ref/wire_formats.schema.json`.
  Axis 4: Target-derived stack bound (`thread_stack_bytes / 4`) across
          `crates/gift-v1-frontend/src/analysis/security/stack_bound.rs`,
          `crates/gift-verifier/src/rust0_ast_verifier.rs`, and Lean `Gift03` & `Gift63`.
  Axis 5: All 7 Class 1 limits laws in
          `crates/gift-v1-frontend/src/workspace/workspace_manifest.rs`.
  Axis 6: All 68 Lean 4 leaf modules under `proofs/lean4/Gift/` have
          0 `sorry`, 0 `admit`, and 0 custom `axiom` outside comments.
  Axis 7: `proofs/THEOREM_INDEX.md` references every active Lean 4 leaf module.

Also preserves the single authoritative `docs/spec/ref/diagnostics.json` & retired mirror check.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

EXPECTED_KEYWORD_COUNT = 22
EXPECTED_GLOBAL_KEYWORD_COUNT = 16
EXPECTED_CONTEXTUAL_KEYWORD_COUNT = 4
EXPECTED_LOOP_KEYWORD_COUNT = 2
EXPECTED_LL1_PRODUCTION_COUNT = 150

EXPECTED_GFC1_OPCODES = [
    "0x01", "0x02", "0x03", "0x04", "0x05", "0x06", "0x07", "0x08", "0x09",
    "0x0A", "0x0B",
    "0x10", "0x11", "0x12", "0x13", "0x14", "0x15", "0x16", "0x17", "0x18", "0x19",
    "0xFF",
]

EXPECTED_CRYPTO_DOMAIN_TOTAL = 22
EXPECTED_SHA256_DOMAIN_COUNT = 12
EXPECTED_BLAKE3_DOMAIN_COUNT = 10
EXPECTED_DOMAIN_18_TAG = "GIFT:GFTSPAN2:FILE:V1\\0"

EXPECTED_LEAN_LEAF_COUNT = 68

RETIRED_DIAGNOSTIC_FILES = [
    "docs/spec/ref/diagnostics_catalog.json",
    "docs/spec/ref/error_codes.json",
    "docs/spec/ref/diagnostics_pending.json",
]

RETIRED_BILINGUAL_MIRRORS = [
    "README.zh-CN.md",
    "docs/guides/QUICKSTART_EN.md",
    "docs/guides/MIGRATION_EN.md",
    "docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md",
    "docs/spec/OVERVIEW_EN.md",
]

_RE_EBNF_COMMENT = re.compile(r"\(\*.*?\*\)", re.DOTALL)
_RE_EBNF_LHS = re.compile(r"^\s*([A-Z][A-Za-z0-9_]*)\s*::=", re.MULTILINE)
_RE_LEAN_COMMENT_START = re.compile(r"/-|--")
_RE_LEAN_BLOCK_TOKEN = re.compile(r"/-|-/")
_RE_LEAN_SORRY = re.compile(r"\bsorry\b")
_RE_LEAN_ADMIT = re.compile(r"\badmit\b")
_RE_LEAN_AXIOM = re.compile(r"(?m)^\s*(?:private\s+|protected\s+)?axiom\b")
_RE_RUST_DOMAIN_CONST = re.compile(
    r'pub\s+const\s+DOMAIN_TAG_(\d{2})\s*:\s*&\[u8\]\s*=\s*b"([^"]+)";'
)
_RE_RUST_DOMAIN_ENTRY = re.compile(
    r"CanonicalDomainTagSpec\s*\{\s*"
    r"id:\s*(\d+),\s*"
    r"tag:\s*(DOMAIN_TAG_\d{2}),\s*"
    r"algorithm:\s*CanonicalHashAlgorithm::(Sha256|Blake3),",
    re.DOTALL,
)


def _strip_lean_comments(src: str) -> str:
    """Strip nested Lean 4 `/- ... -/` block comments and `--` line comments."""
    if "/-" not in src and "--" not in src:
        return src
    out: list[str] = []
    pos = 0
    n = len(src)
    while pos < n:
        m = _RE_LEAN_COMMENT_START.search(src, pos)
        if m is None:
            out.append(src[pos:])
            break
        start = m.start()
        if start > pos:
            out.append(src[pos:start])
        if src[start : start + 2] == "--":
            nl = src.find("\n", start + 2)
            if nl == -1:
                break
            out.append("\n")
            pos = nl + 1
        else:
            depth = 1
            cur = start + 2
            while depth > 0 and cur < n:
                bm = _RE_LEAN_BLOCK_TOKEN.search(src, cur)
                if bm is None:
                    cur = n
                    break
                tok = bm.group(0)
                if tok == "/-":
                    depth += 1
                else:
                    depth -= 1
                cur = bm.end()
            out.append("\n" * src[start:cur].count("\n"))
            pos = cur
    return "".join(out)


def _discover_lean_leaf_modules(root: Path) -> list[Path]:
    lean_root = root / "proofs/lean4/Gift"
    if not lean_root.is_dir():
        return []
    return sorted(
        p for p in lean_root.rglob("*.lean") if p.parent != lean_root
    )


def _check_axis1_surface_syntax(root: Path, errors: list[str]) -> None:
    """Axis 1: 22 keywords & 150 LL(1) productions across tokens.json, grammar.ebnf, Lean Frontend/."""
    tokens_path = root / "docs/spec/ref/tokens.json"
    grammar_path = root / "docs/spec/ref/grammar.ebnf"
    lean_hop1_path = root / "proofs/lean4/Gift/Frontend/Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean"
    lean_ll1_path = root / "proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean"

    keywords: list[str] = []
    if not tokens_path.exists():
        errors.append("Axis 1: Missing docs/spec/ref/tokens.json")
    else:
        try:
            tok_data = json.loads(tokens_path.read_text(encoding="utf-8"))
            summary = tok_data.get("summary", {})
            if summary.get("keyword_count") != EXPECTED_KEYWORD_COUNT:
                errors.append(
                    f"Axis 1: tokens.json summary.keyword_count={summary.get('keyword_count')} != {EXPECTED_KEYWORD_COUNT}"
                )
            if summary.get("global_keyword_count") != EXPECTED_GLOBAL_KEYWORD_COUNT:
                errors.append(
                    f"Axis 1: tokens.json summary.global_keyword_count={summary.get('global_keyword_count')} != {EXPECTED_GLOBAL_KEYWORD_COUNT}"
                )
            if summary.get("contextual_keyword_count") != EXPECTED_CONTEXTUAL_KEYWORD_COUNT:
                errors.append(
                    f"Axis 1: tokens.json summary.contextual_keyword_count={summary.get('contextual_keyword_count')} != {EXPECTED_CONTEXTUAL_KEYWORD_COUNT}"
                )
            if summary.get("loop_domain_keyword_count") != EXPECTED_LOOP_KEYWORD_COUNT:
                errors.append(
                    f"Axis 1: tokens.json summary.loop_domain_keyword_count={summary.get('loop_domain_keyword_count')} != {EXPECTED_LOOP_KEYWORD_COUNT}"
                )
            keywords = tok_data.get("keywords", [])
            if len(keywords) != EXPECTED_KEYWORD_COUNT or len(set(keywords)) != EXPECTED_KEYWORD_COUNT:
                errors.append(
                    f"Axis 1: tokens.json keywords list has {len(keywords)} entries ({len(set(keywords))} unique), expected {EXPECTED_KEYWORD_COUNT}"
                )
            tiers = tok_data.get("keyword_tiers", {})
            tier_union = (
                set(tiers.get("global", []))
                | set(tiers.get("contextual", []))
                | set(tiers.get("loop_domain", []))
            )
            if tier_union != set(keywords):
                errors.append("Axis 1: tokens.json keyword_tiers union does not match keywords list")
        except Exception as exc:
            errors.append(f"Axis 1: tokens.json invalid JSON: {exc}")

    if not grammar_path.exists():
        errors.append("Axis 1: Missing docs/spec/ref/grammar.ebnf")
    else:
        gram_clean = _RE_EBNF_COMMENT.sub("", grammar_path.read_text(encoding="utf-8"))
        lhs_list = _RE_EBNF_LHS.findall(gram_clean)
        if len(lhs_list) != EXPECTED_LL1_PRODUCTION_COUNT:
            errors.append(
                f"Axis 1: grammar.ebnf has {len(lhs_list)} LL(1) productions, expected {EXPECTED_LL1_PRODUCTION_COUNT}"
            )
        if len(set(lhs_list)) != len(lhs_list):
            errors.append("Axis 1: grammar.ebnf contains duplicate LHS nonterminal productions")
        for kw in keywords:
            if f"'{kw}'" not in gram_clean:
                errors.append(f"Axis 1: grammar.ebnf missing quoted terminal for keyword '{kw}'")

    if not lean_hop1_path.exists():
        errors.append("Axis 1: Missing Lean Frontend Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean")
    else:
        hop1_clean = _strip_lean_comments(lean_hop1_path.read_text(encoding="utf-8"))
        if "theorem p1Knee_keyword_budget" not in hop1_clean or "= 22" not in hop1_clean:
            errors.append("Axis 1: Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean missing 22-keyword budget theorem")

    if not lean_ll1_path.exists():
        errors.append("Axis 1: Missing Lean Frontend Gift14_Complete44LL1Grammar.lean")


def _check_axis2_gfc1_opcodes(root: Path, wire_data: dict | None, errors: list[str]) -> None:
    """Axis 2: GFC1 v2 22 opcodes across gift-verifier, wire_formats.schema.json, and Lean Wall2/."""
    gfc1_path = root / "crates/gift-verifier/src/gfc1_cert.rs"
    if not gfc1_path.exists():
        errors.append("Axis 2: Missing crates/gift-verifier/src/gfc1_cert.rs")
    else:
        gfc1_src = gfc1_path.read_text(encoding="utf-8")
        for op in EXPECTED_GFC1_OPCODES:
            if not re.search(rf"\b{op}\b", gfc1_src, re.IGNORECASE):
                errors.append(f"Axis 2: gfc1_cert.rs missing GFC1 v2 opcode {op}")
        if not re.search(r"\b0x00\b", gfc1_src, re.IGNORECASE):
            errors.append("Axis 2: gfc1_cert.rs missing 0x00 fail-closed opcode guard")

    if wire_data is not None:
        gfc1_fmt = next(
            (f for f in wire_data.get("formats", []) if f.get("id") == "GFC1_V2"),
            None,
        )
        if gfc1_fmt is None:
            errors.append("Axis 2: wire_formats.schema.json missing GFC1_V2 format entry")
        else:
            policy = gfc1_fmt.get("opcode_policy", {})
            if policy.get("total_opcodes") != len(EXPECTED_GFC1_OPCODES):
                errors.append(
                    f"Axis 2: wire_formats.schema.json GFC1_V2 total_opcodes={policy.get('total_opcodes')} != {len(EXPECTED_GFC1_OPCODES)}"
                )
            if str(policy.get("invalid_fail_closed", "")).upper() != "0X00":
                errors.append(
                    f"Axis 2: wire_formats.schema.json GFC1_V2 invalid_fail_closed={policy.get('invalid_fail_closed')!r} != '0x00'"
                )
            schema_ops = [
                str(entry.get("opcode", "")).upper()
                for entry in policy.get("opcodes", [])
            ]
            expected_upper = [op.upper() for op in EXPECTED_GFC1_OPCODES]
            if schema_ops != expected_upper:
                errors.append(
                    f"Axis 2: wire_formats.schema.json GFC1_V2 opcodes ({len(schema_ops)}) do not match canonical 22-opcode set"
                )

    lean_wall2_checks = [
        ("proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean", ["inductive Rule where", "farkasAdd", "mapSelectSame"]),
        ("proofs/lean4/Gift/Wall2/Gift22_NonlinearPolyConeIntervalCert.lean", ["intervalCert_eq_unsat", "PolyCone"]),
        ("proofs/lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean", ["wall2_gfc1_soundness"]),
        ("proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean", ["wall2_cert_sound"]),
    ]
    for rel, needles in lean_wall2_checks:
        lp = root / rel
        if not lp.exists():
            errors.append(f"Axis 2: Missing Lean Wall2 module {rel}")
        else:
            txt = _strip_lean_comments(lp.read_text(encoding="utf-8"))
            for needle in needles:
                if needle not in txt:
                    errors.append(f"Axis 2: {rel} missing Wall 2 GFC1 symbol `{needle}`")


def _check_axis3_crypto_domains(root: Path, wire_data: dict | None, errors: list[str]) -> None:
    """Axis 3: 22 crypto domains (12 SHA-256 + 10 BLAKE3, incl. GFTSPAN2 Domain 18)."""
    schema_domains: dict[int, tuple[str, str]] = {}
    if wire_data is not None:
        reg = wire_data.get("domain_separation_registry", {})
        if reg.get("total") != EXPECTED_CRYPTO_DOMAIN_TOTAL:
            errors.append(
                f"Axis 3: wire_formats.schema.json domain_separation_registry.total={reg.get('total')} != {EXPECTED_CRYPTO_DOMAIN_TOTAL}"
            )
        if reg.get("tcb_sha256_count") != EXPECTED_SHA256_DOMAIN_COUNT:
            errors.append(
                f"Axis 3: wire_formats.schema.json tcb_sha256_count={reg.get('tcb_sha256_count')} != {EXPECTED_SHA256_DOMAIN_COUNT}"
            )
        if reg.get("non_tcb_blake3_count") != EXPECTED_BLAKE3_DOMAIN_COUNT:
            errors.append(
                f"Axis 3: wire_formats.schema.json non_tcb_blake3_count={reg.get('non_tcb_blake3_count')} != {EXPECTED_BLAKE3_DOMAIN_COUNT}"
            )
        domains = reg.get("domains", [])
        if len(domains) != EXPECTED_CRYPTO_DOMAIN_TOTAL:
            errors.append(
                f"Axis 3: wire_formats.schema.json domains list length={len(domains)} != {EXPECTED_CRYPTO_DOMAIN_TOTAL}"
            )
        sha_count = 0
        b3_count = 0
        for d in domains:
            did = d.get("id")
            tag = str(d.get("tag", ""))
            alg = str(d.get("algorithm", ""))
            if isinstance(did, int):
                schema_domains[did] = (tag, alg)
            if alg == "SHA-256":
                sha_count += 1
            elif alg == "BLAKE3":
                b3_count += 1
        if sha_count != EXPECTED_SHA256_DOMAIN_COUNT or b3_count != EXPECTED_BLAKE3_DOMAIN_COUNT:
            errors.append(
                f"Axis 3: wire_formats.schema.json domain algorithm split is {sha_count} SHA-256 + {b3_count} BLAKE3, expected {EXPECTED_SHA256_DOMAIN_COUNT} + {EXPECTED_BLAKE3_DOMAIN_COUNT}"
            )
        dom18 = schema_domains.get(18)
        if dom18 != (EXPECTED_DOMAIN_18_TAG, "SHA-256"):
            errors.append(
                f"Axis 3: wire_formats.schema.json Domain 18={dom18!r}, expected ({EXPECTED_DOMAIN_18_TAG!r}, 'SHA-256')"
            )

    codec_wire = root / "crates/gift-codec/src/wire_types.rs"
    if not codec_wire.exists():
        errors.append("Axis 3: Missing crates/gift-codec/src/wire_types.rs")
    else:
        wt_src = codec_wire.read_text(encoding="utf-8")
        const_map: dict[int, str] = {
            int(num): tag for num, tag in _RE_RUST_DOMAIN_CONST.findall(wt_src)
        }
        if len(const_map) != EXPECTED_CRYPTO_DOMAIN_TOTAL:
            errors.append(
                f"Axis 3: gift-codec/src/wire_types.rs defines {len(const_map)} DOMAIN_TAG_* constants, expected {EXPECTED_CRYPTO_DOMAIN_TOTAL}"
            )
        if const_map.get(18) != EXPECTED_DOMAIN_18_TAG:
            errors.append(
                f"Axis 3: gift-codec/src/wire_types.rs DOMAIN_TAG_18={const_map.get(18)!r}, expected {EXPECTED_DOMAIN_18_TAG!r}"
            )
        entries = _RE_RUST_DOMAIN_ENTRY.findall(wt_src)
        if len(entries) != EXPECTED_CRYPTO_DOMAIN_TOTAL:
            errors.append(
                f"Axis 3: gift-codec/src/wire_types.rs CANONICAL_DOMAIN_REGISTRY has {len(entries)} entries, expected {EXPECTED_CRYPTO_DOMAIN_TOTAL}"
            )
        rust_sha = sum(1 for _, _, alg in entries if alg == "Sha256")
        rust_b3 = sum(1 for _, _, alg in entries if alg == "Blake3")
        if rust_sha != EXPECTED_SHA256_DOMAIN_COUNT or rust_b3 != EXPECTED_BLAKE3_DOMAIN_COUNT:
            errors.append(
                f"Axis 3: gift-codec/src/wire_types.rs registry split is {rust_sha} Sha256 + {rust_b3} Blake3, expected {EXPECTED_SHA256_DOMAIN_COUNT} + {EXPECTED_BLAKE3_DOMAIN_COUNT}"
            )
        for id_str, tag_const, alg in entries:
            did = int(id_str)
            rust_tag = const_map.get(did)
            rust_alg = "SHA-256" if alg == "Sha256" else "BLAKE3"
            if did in schema_domains:
                exp_tag, exp_alg = schema_domains[did]
                if rust_tag != exp_tag or rust_alg != exp_alg:
                    errors.append(
                        f"Axis 3: Domain {did:02d} mismatch between wire_types.rs ({rust_tag!r}, {rust_alg}) and wire_formats.schema.json ({exp_tag!r}, {exp_alg})"
                    )

    verifier_cert = root / "crates/gift-verifier/src/gfc1_cert.rs"
    verifier_alethe = root / "crates/gift-verifier/src/alethe_to_gfc1.rs"
    if verifier_cert.exists():
        vc_src = verifier_cert.read_text(encoding="utf-8")
        if 'b"GIFT:GFC1:V2:CERT\\0"' not in vc_src:
            errors.append("Axis 3: gift-verifier/src/gfc1_cert.rs missing domain tag b\"GIFT:GFC1:V2:CERT\\0\"")
    else:
        errors.append("Axis 3: Missing crates/gift-verifier/src/gfc1_cert.rs")
    if verifier_alethe.exists():
        va_src = verifier_alethe.read_text(encoding="utf-8")
        if 'b"GIFT:GFC1:V2:PROOF_FRAME\\0"' not in va_src:
            errors.append("Axis 3: gift-verifier/src/alethe_to_gfc1.rs missing domain tag b\"GIFT:GFC1:V2:PROOF_FRAME\\0\"")
    else:
        errors.append("Axis 3: Missing crates/gift-verifier/src/alethe_to_gfc1.rs")


def _check_axis4_stack_bound(root: Path, errors: list[str]) -> None:
    """Axis 4: Target-derived stack bound (`thread_stack_bytes / 4`) across Rust & Lean."""
    sb_path = root / "crates/gift-v1-frontend/src/analysis/security/stack_bound.rs"
    if not sb_path.exists():
        errors.append("Axis 4: Missing crates/gift-v1-frontend/src/analysis/security/stack_bound.rs")
    else:
        sb_src = sb_path.read_text(encoding="utf-8")
        for needle in ("thread_stack_bytes / 4", "max_step_stack_bytes", "from_thread_stack"):
            if needle not in sb_src:
                errors.append(f"Axis 4: stack_bound.rs missing `{needle}`")

    ast_path = root / "crates/gift-verifier/src/rust0_ast_verifier.rs"
    if not ast_path.exists():
        errors.append("Axis 4: Missing crates/gift-verifier/src/rust0_ast_verifier.rs")
    else:
        ast_src = ast_path.read_text(encoding="utf-8")
        if "TargetStackPolicy" not in ast_src:
            errors.append("Axis 4: rust0_ast_verifier.rs missing TargetStackPolicy")
        if "/ 4" not in ast_src or "thread_stack_bytes" not in ast_src:
            errors.append("Axis 4: rust0_ast_verifier.rs missing thread_stack_bytes / 4 Class 1 law")

    lean_stack_targets = [
        ("proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean", "traceStackBytes_le_target_bound"),
        ("proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean", "wall2_stack_soundness_target_derived"),
    ]
    for rel, thm in lean_stack_targets:
        lp = root / rel
        if not lp.exists():
            errors.append(f"Axis 4: Missing Lean file {rel}")
        else:
            cleaned = _strip_lean_comments(lp.read_text(encoding="utf-8"))
            if thm not in cleaned:
                errors.append(f"Axis 4: {rel} missing parameterized theorem {thm}")
            if "/ 4" not in cleaned:
                errors.append(f"Axis 4: {rel} missing `/ 4` target-derived stack bound law")


def _check_axis5_class1_limits_laws(root: Path, errors: list[str]) -> None:
    """Axis 5: All 7 Class 1 limits laws in workspace_manifest.rs."""
    wm_path = root / "crates/gift-v1-frontend/src/workspace/workspace_manifest.rs"
    wm_dir = root / "crates/gift-v1-frontend/src/workspace/workspace_manifest"
    if wm_path.exists():
        wm_src = wm_path.read_text(encoding="utf-8")
    elif wm_dir.is_dir():
        wm_src = "\n".join(
            f.read_text(encoding="utf-8")
            for f in sorted(wm_dir.rglob("*.rs"))
            if f.name != "tests.rs"
        )
    else:
        errors.append("Axis 5: Missing crates/gift-v1-frontend/src/workspace/workspace_manifest(.rs|/mod.rs)")
        return
    fn_idx = wm_src.find("pub fn validate_class1_laws")
    if fn_idx == -1:
        errors.append("Axis 5: workspace_manifest.rs missing `pub fn validate_class1_laws`")
        return
    # Inspect the validate_class1_laws implementation region (bounded window for speed)
    law_body = wm_src[fn_idx : fn_idx + 8000]
    required_law_checks = [
        ("Law 1 (target ptr_bytes in {4,8} & thread_stack_bytes > 0)", ("target.ptr_bytes != 4", "target.ptr_bytes != 8", "target.thread_stack_bytes == 0")),
        ("Law 2 (codec zone_c > 3*max_cps_recursion_depth & zone_a <= zone_c)", ("max_cps_recursion_depth", "zone_c_max_depth", "zone_a_max_depth")),
        ("Law 3 (observe ring_cap power-of-two >= 64 & default <= max series)", ("ring_cap.is_power_of_two()", "ring_cap >= 64", "default_series_per_metric")),
        ("Law 4 (ops k8s_termination_grace_secs >= pre_stop + ceil(shutdown/1000) + buffer)", ("k8s_termination_grace_secs", "k8s_pre_stop_secs", "shutdown_grace_ms.div_ceil(1000)", "k8s_safety_buffer_secs")),
        ("Law 5 (runtime inbox_retention_secs >= 2 * broker_topic_retention_secs)", ("inbox_retention_secs", "broker_topic_retention_secs", "saturating_mul(2)")),
        ("Law 6 (resilience bps/backoff/probes/codel bounds)", ("cb_failure_threshold_bps", "retry_backoff_base_ms", "cb_half_open_max_probes", "cb_half_open_success_threshold", "codel_target_sojourn_ms")),
        ("Law 7 (target effective_step_stack_bytes <= thread_stack_bytes / 4)", ("effective_step_stack_bytes",)),
    ]
    for label, needles in required_law_checks:
        for needle in needles:
            if needle not in law_body:
                errors.append(f"Axis 5: workspace_manifest.rs missing {label} check token `{needle}`")
                break
    if "thread_stack_bytes / 4" not in wm_src:
        errors.append("Axis 5: workspace_manifest.rs missing `thread_stack_bytes / 4` Class 1 stack ceiling")


def _check_axis6_lean_soundness(root: Path, leaves: list[Path], errors: list[str]) -> None:
    """Axis 6: All >=68 Lean 4 leaf modules under proofs/lean4/Gift/ have 0 sorry/admit/axiom."""
    if len(leaves) < EXPECTED_LEAN_LEAF_COUNT:
        errors.append(
            f"Axis 6: Expected at least {EXPECTED_LEAN_LEAF_COUNT} Lean 4 leaf modules under proofs/lean4/Gift/, found {len(leaves)}"
        )
    for lp in leaves:
        rel = lp.relative_to(root).as_posix()
        cleaned = _strip_lean_comments(lp.read_text(encoding="utf-8"))
        if _RE_LEAN_SORRY.search(cleaned):
            errors.append(f"Axis 6: {rel} contains forbidden `sorry` outside comments")
        if _RE_LEAN_ADMIT.search(cleaned):
            errors.append(f"Axis 6: {rel} contains forbidden `admit` outside comments")
        if _RE_LEAN_AXIOM.search(cleaned):
            errors.append(f"Axis 6: {rel} contains forbidden custom `axiom` outside comments")


def _check_axis7_theorem_index(root: Path, leaves: list[Path], errors: list[str]) -> None:
    """Axis 7: proofs/THEOREM_INDEX.md references every active Lean 4 leaf module."""
    idx_path = root / "proofs/THEOREM_INDEX.md"
    if not idx_path.exists():
        errors.append("Axis 7: Missing proofs/THEOREM_INDEX.md")
        return
    idx_txt = idx_path.read_text(encoding="utf-8")
    proofs_dir = root / "proofs"
    for lp in leaves:
        rel_from_proofs = lp.relative_to(proofs_dir).as_posix()
        if rel_from_proofs not in idx_txt:
            errors.append(f"Axis 7: proofs/THEOREM_INDEX.md missing reference to {rel_from_proofs}")


def _check_diagnostics_and_retired_mirrors(root: Path, errors: list[str]) -> None:
    """Single authoritative diagnostics.json & retired legacy/bilingual mirror guard."""
    diag_path = root / "docs/spec/ref/diagnostics.json"
    if not diag_path.exists():
        errors.append("Missing docs/spec/ref/diagnostics.json")
    else:
        try:
            data = json.loads(diag_path.read_text(encoding="utf-8"))
            items = data.get("codes", data.get("diagnostics", data.get("entries", [])))
            if not isinstance(items, (list, dict)) or len(items) < 200:
                errors.append(
                    f"diagnostics.json has unexpected entry count: {len(items) if isinstance(items, (list, dict)) else 'invalid'}"
                )
        except Exception as exc:
            errors.append(f"diagnostics.json invalid JSON: {exc}")

    for rel in RETIRED_DIAGNOSTIC_FILES:
        if (root / rel).exists():
            errors.append(f"Retired fragmented diagnostic file still present: {rel}")

    for rel in RETIRED_BILINGUAL_MIRRORS:
        if (root / rel).exists():
            errors.append(f"Retired bilingual mirror still present: {rel}")


def run_parity_check(root: Path) -> list[str]:
    """Run all 7 deep Lean-Rust-Spec parity axes plus diagnostic/mirror hygiene."""
    errors: list[str] = []

    wire_data: dict | None = None
    wire_path = root / "docs/spec/ref/wire_formats.schema.json"
    if not wire_path.exists():
        errors.append("Missing docs/spec/ref/wire_formats.schema.json")
    else:
        try:
            wire_data = json.loads(wire_path.read_text(encoding="utf-8"))
        except Exception as exc:
            errors.append(f"wire_formats.schema.json invalid JSON: {exc}")

    leaves = _discover_lean_leaf_modules(root)

    _check_axis1_surface_syntax(root, errors)
    _check_axis2_gfc1_opcodes(root, wire_data, errors)
    _check_axis3_crypto_domains(root, wire_data, errors)
    _check_axis4_stack_bound(root, errors)
    _check_axis5_class1_limits_laws(root, errors)
    _check_axis6_lean_soundness(root, leaves, errors)
    _check_axis7_theorem_index(root, leaves, errors)
    _check_diagnostics_and_retired_mirrors(root, errors)

    return errors


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    errs = run_parity_check(root)
    if errs:
        print(f"[FAIL] 7-Axis Lean-Rust parity check failed ({len(errs)} issues):")
        for e in errs:
            print(f"  - {e}")
        return 1
    leaf_count = len(_discover_lean_leaf_modules(root))
    print(
        "[PASS] 7-Axis Deep Lean-Rust Parity verified: "
        "Axis 1 (22 keywords / 150 LL(1) productions), "
        "Axis 2 (22 GFC1 v2 opcodes), "
        "Axis 3 (22 crypto domains: 12 SHA-256 + 10 BLAKE3 incl. GFTSPAN2 Domain 18), "
        "Axis 4 (thread_stack_bytes / 4 target-derived stack bound), "
        "Axis 5 (7 Class 1 limits laws), "
        f"Axis 6 ({leaf_count} Lean 4 leaf modules (>={EXPECTED_LEAN_LEAF_COUNT}): 0 sorry / 0 admit / 0 custom axiom), "
        f"Axis 7 (THEOREM_INDEX.md {leaf_count}/{leaf_count} coverage)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
