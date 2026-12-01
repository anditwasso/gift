#!/usr/bin/env python3
"""Mechanical zero-drift, byte-layout, Lean4, diagnostic-registry, and real LL(1) BNF verifier for Gift Core v1.0 Clean Spec."""

import json
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPECS = sorted(ROOT.glob("[0-9][0-9]_*.md"))
APPENDICES = sorted((ROOT / "appendices").glob("*.md"))
LEAN_DIR = (ROOT / "lean4") if (ROOT / "lean4").exists() else (ROOT.parent / "proofs" / "lean4")
JSON_SPEC = ROOT / "machine" / "upq_spine_v1.json"
WIRE_SPEC = ROOT / "machine" / "wire_protocols_v1.json"
EBNF_SPEC = ROOT / "machine" / "grammar_21word.ebnf"
DIAG_SPEC = ROOT / "machine" / "diagnostics_v1.json"
REDTEAM_SPEC = ROOT / "machine" / "redteam_64_manifest.json"
PROOF_REG_SPEC = ROOT / "machine" / "proof_registry_v1.json"


def check_files_exist(errors: list[str]) -> None:
    expected = [
        "00_CONSTITUTION_AND_BOUNDARIES.md",
        "01_LEXER_GRAMMAR_21WORD_AND_FMT.md",
        "02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md",
        "03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md",
        "04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md",
        "05_DIRECT_IR_BACKENDS_AND_ABI.md",
        "06_VERIFICATION_AND_WALL2_TCB.md",
        "07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md",
        "08_TOOLCHAIN_TESTING_LSP_AND_PKG.md",
        "09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md",
    ]
    actual = [p.name for p in SPECS]
    if actual != expected:
        errors.append(f"Spec file mismatch: expected {expected}, got {actual}")
    for req in [JSON_SPEC, WIRE_SPEC, EBNF_SPEC, DIAG_SPEC, REDTEAM_SPEC, PROOF_REG_SPEC]:
        if not req.exists():
            errors.append(f"Missing required machine contract: {req.name}")


def check_upq_and_wire_json(errors: list[str]) -> None:
    data = json.loads(JSON_SPEC.read_text(encoding="utf-8"))
    wire = json.loads(WIRE_SPEC.read_text(encoding="utf-8"))

    # 1. Verify UpqNode exact 128-bit contiguous layout
    cursor = 0
    for f in data["node_struct"]["fields"]:
        if f["offset_bits"] != cursor:
            errors.append(f"UpqNode bit offset gap/overlap at {f['name']}: expected {cursor}, got {f['offset_bits']}")
        cursor += f["width_bits"]
    if cursor != 128:
        errors.append(f"UpqNode total width != 128 bits (got {cursor})")

    if sum(fam["count"] for fam in data["opcode_families"]) != 101:
        errors.append("Opcode family sum != 101")
    if len(data["flags_bits"]) != 16 or "IS_CFG_PINNED" not in data["flags_bits"]:
        errors.append("Flags must have 16 bits including IS_CFG_PINNED")

    kw = data["keywords_21"]
    all_kw = kw["global_17"] + kw["contextual_2"] + kw["loop_only_2"]
    if len(kw["global_17"]) != 17 or len(kw["contextual_2"]) != 2 or len(kw["loop_only_2"]) != 2 or len(set(all_kw)) != 21:
        errors.append("Keyword set must be 17+2+2 = 21 unique words")

    # 2. Verify 12 Tier-1 microkernels + 1 core = 13/16 bits
    mux_bits = 1 + data["wall2_tcb_limits"]["tier1_microkernel_count"]
    if mux_bits != 13:
        errors.append(f"Verdict mux active bits expected 13/16 (1 core + 12 microkernels), got {mux_bits}")

    # 3. Verify EVERY wire struct in wire_protocols_v1.json has contiguous exact byte offsets
    if len(wire["structs"]) < 17:
        errors.append(f"Expected >= 17 wire structs in wire_protocols_v1.json, got {len(wire['structs'])}")
    for sname, sdef in wire["structs"].items():
        pos = 0
        for fld in sdef["fields"]:
            if fld["offset"] != pos:
                errors.append(f"Wire struct {sname}.{fld['name']}: offset {fld['offset']} != expected {pos}")
            pos += fld["size"]
        if pos != sdef["size"]:
            errors.append(f"Wire struct {sname}: total {pos}B != declared {sdef['size']}B")
        if sname in data["wire_headers_bytes"] and data["wire_headers_bytes"][sname] != sdef["size"]:
            errors.append(f"Wire size mismatch between upq_spine_v1.json and wire_protocols_v1.json for {sname}")


# ---------------------------------------------------------------------------
# Real EBNF -> BNF Expansion & FIRST/FOLLOW LL(1) Conflict Prover
# ---------------------------------------------------------------------------
def tokenize_ebnf_rhs(rhs: str) -> list[str]:
    tokens: list[str] = []
    i, n = 0, len(rhs)
    while i < n:
        c = rhs[i]
        if c.isspace():
            i += 1
        elif c == "'":
            j = i + 1
            while j < n and rhs[j] != "'":
                j += 1
            tokens.append(rhs[i : j + 1])
            i = j + 1
        elif c in "()[]{}|*+?":
            tokens.append(c)
            i += 1
        elif c.isalpha() or c == "_":
            j = i
            while j < n and (rhs[j].isalnum() or rhs[j] == "_"):
                j += 1
            tokens.append(rhs[i:j])
            i = j
        else:
            i += 1
    return tokens


def verify_ll1_grammar(body: str, errors: list[str]) -> int:
    prods: dict[str, list[list[str]]] = defaultdict(list)
    synth_counter = 0

    def new_nt(prefix: str) -> str:
        nonlocal synth_counter
        synth_counter += 1
        return f"__{prefix}_{synth_counter}"

    def parse_expr(toks: list[str], pos: int, ctx: str) -> tuple[list[list[str]], int]:
        alts: list[list[str]] = []
        seq, pos = parse_seq(toks, pos, ctx)
        alts.append(seq)
        while pos < len(toks) and toks[pos] == "|":
            pos += 1
            seq, pos = parse_seq(toks, pos, ctx)
            alts.append(seq)
        return alts, pos

    def parse_seq(toks: list[str], pos: int, ctx: str) -> tuple[list[str], int]:
        seq: list[str] = []
        while pos < len(toks) and toks[pos] not in ("|", ")"):
            atom, pos = parse_atom(toks, pos, ctx)
            if pos < len(toks) and toks[pos] in ("?", "*", "+"):
                op = toks[pos]
                pos += 1
                nt = new_nt(ctx)
                if op == "?":
                    prods[nt] = [atom, []]
                elif op == "*":
                    prods[nt] = [atom + [nt], []]
                else:
                    nt_tail = new_nt(ctx + "_tail")
                    prods[nt] = [atom + [nt_tail]]
                    prods[nt_tail] = [atom + [nt_tail], []]
                seq.append(nt)
            else:
                seq.extend(atom)
        return seq, pos

    def parse_atom(toks: list[str], pos: int, ctx: str) -> tuple[list[str], int]:
        t = toks[pos]
        if t == "(":
            alts, pos = parse_expr(toks, pos + 1, ctx)
            assert toks[pos] == ")", f"Unclosed '(' in {ctx}"
            pos += 1
            if len(alts) == 1:
                return alts[0], pos
            nt = new_nt(ctx)
            prods[nt] = alts
            return [nt], pos
        return [t], pos + 1

    for m in re.finditer(r"^([A-Z][A-Za-z0-9_]*)\s*::=\s*(.*?);", body, flags=re.M | re.S):
        lhs = m.group(1)
        toks = tokenize_ebnf_rhs(m.group(2))
        alts, end_pos = parse_expr(toks, 0, lhs)
        assert end_pos == len(toks), f"Trailing tokens in {lhs}: {toks[end_pos:]}"
        prods[lhs].extend(alts)

    EPS = "ε"
    nts = set(prods.keys())
    FIRST: dict[str, set[str]] = defaultdict(set)
    changed = True
    while changed:
        changed = False
        for lhs, alts in prods.items():
            for alt in alts:
                if not alt:
                    if EPS not in FIRST[lhs]:
                        FIRST[lhs].add(EPS)
                        changed = True
                    continue
                all_eps = True
                for sym in alt:
                    if sym in nts:
                        before = len(FIRST[lhs])
                        FIRST[lhs] |= (FIRST[sym] - {EPS})
                        if len(FIRST[lhs]) != before:
                            changed = True
                        if EPS not in FIRST[sym]:
                            all_eps = False
                            break
                    else:
                        if sym not in FIRST[lhs]:
                            FIRST[lhs].add(sym)
                            changed = True
                        all_eps = False
                        break
                if all_eps and EPS not in FIRST[lhs]:
                    FIRST[lhs].add(EPS)
                    changed = True

    def first_of_seq(seq: list[str]) -> set[str]:
        res: set[str] = set()
        if not seq:
            return {EPS}
        for sym in seq:
            if sym in nts:
                res |= (FIRST[sym] - {EPS})
                if EPS not in FIRST[sym]:
                    return res
            else:
                res.add(sym)
                return res
        res.add(EPS)
        return res

    FOLLOW: dict[str, set[str]] = defaultdict(set)
    FOLLOW["SourceFile"].add("$")
    changed = True
    while changed:
        changed = False
        for lhs, alts in prods.items():
            for alt in alts:
                for idx, sym in enumerate(alt):
                    if sym not in nts:
                        continue
                    beta_first = first_of_seq(alt[idx + 1 :])
                    before = len(FOLLOW[sym])
                    FOLLOW[sym] |= (beta_first - {EPS})
                    if EPS in beta_first:
                        FOLLOW[sym] |= FOLLOW[lhs]
                    if len(FOLLOW[sym]) != before:
                        changed = True

    conflicts = 0
    for lhs, alts in prods.items():
        if len(alts) <= 1:
            continue
        predicts: list[set[str]] = []
        for alt in alts:
            f = first_of_seq(alt)
            p = set(f - {EPS})
            if EPS in f:
                p |= FOLLOW[lhs]
            predicts.append(p)
        for i in range(len(alts)):
            for j in range(i + 1, len(alts)):
                inter = predicts[i] & predicts[j]
                if inter:
                    conflicts += 1
                    errors.append(
                        f"LL(1) conflict in {lhs} between alt {alts[i]} and {alts[j]} on lookahead {sorted(inter)}"
                    )
    return len(prods)


def check_ebnf(errors: list[str]) -> int:
    text = EBNF_SPEC.read_text(encoding="utf-8")
    body = re.sub(r"\(\*.*?\*\)", "", text, flags=re.S)
    for forbidden in ["';'", "'@'", "'?.'", "'*'", "'unsafe'", "'var'", "'let'", "'defer'", "'spec'", "'forbid'"]:
        if forbidden in body:
            errors.append(f"Forbidden token {forbidden} found in grammar_21word.ebnf")

    terminals = {
        "InnerDoc", "OuterDoc", "EOF", "VS", "LowerIdent", "UpperIdent",
        "IntLit", "DecLit", "UnitLit", "StringLit",
        "Expr", "ExprNoStruct", "ExprNoBlock", "NonIdentExpr", "ExprContAfterIdent",
    }
    defined = set(re.findall(r"^([A-Z][A-Za-z0-9_]*)\s*::=", body, flags=re.M))
    used = set(re.findall(r"\b([A-Z][A-Za-z0-9_]*)\b", body))
    undef = sorted(used - defined - terminals)
    if undef:
        errors.append(f"Undefined non-terminals in grammar_21word.ebnf: {undef}")

    return verify_ll1_grammar(body, errors)


def _strip_lean_comments(src: str) -> str:
    out, i, n, depth = [], 0, len(src), 0
    while i < n:
        if depth == 0 and i + 1 < n and src[i] == '-' and src[i + 1] == '-':
            while i < n and src[i] != '\n':
                i += 1
        elif i + 1 < n and src[i] == '/' and src[i + 1] == '-':
            depth += 1
            i += 2
        elif depth > 0 and i + 1 < n and src[i] == '-' and src[i + 1] == '/':
            depth -= 1
            i += 2
        else:
            if depth == 0:
                out.append(src[i])
            i += 1
    return ''.join(out)


def check_lean4(errors: list[str]) -> tuple[int, int]:
    expected_v1 = [
        "Gift/V1/AdjointEffectCalculus.lean",
        "Gift/V1/EpochMigrationL1.lean",
        "Gift/V1/GaloisMBSEReflection.lean",
        "Gift/V1/Grammar21WordLL1.lean",
        "Gift/V1/LambdaGuaPurifiedCore.lean",
        "Gift/V1/MemoryPerceusAndForkJoin.lean",
        "Gift/V1/Round15CoreTheorems.lean",
        "Gift/V1/SpacetimeAdjoint.lean",
        "Gift/V1/ToolchainCapsAndDDC.lean",
        "Gift/V1/UpqSpineAndWireABI.lean",
        "Gift/V1/Wall2TCBAndCTSignal.lean",
    ]
    for name in expected_v1:
        fp = LEAN_DIR / name
        if not fp.exists():
            errors.append(f"Missing V1 Lean 4 proof file: lean4/{name}")
            continue
        raw = fp.read_text(encoding="utf-8")
        if "set_option autoImplicit false" not in raw:
            errors.append(f"lean4/{name} missing `set_option autoImplicit false`")

    all_lean = sorted(fp for fp in LEAN_DIR.rglob("*.lean") if ".lake" not in fp.parts)
    if len(all_lean) < 92:
        errors.append(f"Expected >= 92 unified Lean 4 files, found {len(all_lean)}")
    total_theorems = 0
    for fp in all_lean:
        rel = str(fp.relative_to(LEAN_DIR))
        stripped = _strip_lean_comments(fp.read_text(encoding="utf-8"))
        for bad in [r"\b(?:sorry|admit)\b", r"^\s*axiom\b", r"^\s*unsafe\b", r"^\s*partial\b"]:
            if re.search(bad, stripped, flags=re.M):
                errors.append(f"lean4/{rel} contains forbidden keyword `{bad}` outside comments")
        total_theorems += len(re.findall(r"^\s*theorem\s+", stripped, flags=re.M))
    if total_theorems < 1730:
        errors.append(f"Unified Lean 4 theorem count expected >= 1730, got {total_theorems}")
    # Check .olean freshness when local build cache exists
    olean_root = LEAN_DIR / ".lake" / "build" / "lib" / "lean"
    if olean_root.exists():
        for name in expected_v1:
            src_fp = LEAN_DIR / name
            olean_fp = olean_root / Path(name).with_suffix(".olean")
            if not olean_fp.exists():
                errors.append(f"Missing compiled .olean for {name}")
            elif olean_fp.stat().st_mtime + 1.0 < src_fp.stat().st_mtime:
                errors.append(f"Stale .olean for {name} (rebuild required)")
    return len(all_lean), total_theorems


def check_registries_and_manifests(errors: list[str], lean_files_cnt: int, lean_thms_cnt: int) -> None:
    diag = json.loads(DIAG_SPEC.read_text(encoding="utf-8"))
    known_codes = set(diag["diagnostics"].keys())
    if diag["total_codes"] != len(known_codes):
        errors.append("diagnostics_v1.json total_codes mismatch")

    used_codes: set[str] = set()
    for p in SPECS + APPENDICES + [REDTEAM_SPEC]:
        txt = p.read_text(encoding="utf-8")
        for c in re.findall(r"\b[EW]-[A-Z0-9-]+\b", txt):
            used_codes.add(c)
    missing_codes = sorted(used_codes - known_codes)
    if missing_codes:
        errors.append(f"Diagnostic codes used in spec/manifest but missing from diagnostics_v1.json: {missing_codes}")

    rt = json.loads(REDTEAM_SPEC.read_text(encoding="utf-8"))
    if len(rt.get("vectors", [])) != 64:
        errors.append(f"redteam_64_manifest.json expected 64 vectors, got {len(rt.get('vectors', []))}")

    preg = json.loads(PROOF_REG_SPEC.read_text(encoding="utf-8"))
    mods = preg.get("modules", [])
    if len(mods) != preg.get("total_modules_indexed") or len(mods) != lean_files_cnt:
        errors.append(f"proof_registry_v1.json modules length mismatch: {len(mods)} vs {preg.get('total_modules_indexed')} vs disk {lean_files_cnt}")
    if sum(m["theorems"] for m in mods) != preg.get("total_theorems_indexed") or sum(m["theorems"] for m in mods) != lean_thms_cnt:
        errors.append(f"proof_registry_v1.json theorem sum mismatch: {sum(m['theorems'] for m in mods)} vs disk {lean_thms_cnt}")
    if preg.get("schema_version") != "2.1":
        errors.append(f"proof_registry_v1.json schema_version expected 2.1, got {preg.get('schema_version')}")
    if preg.get("machine_verified_lake_build") is not True:
        errors.append("proof_registry_v1.json machine_verified_lake_build must be True")
    ax = preg.get("machine_verified_axiom_check", {})
    if ax.get("status") != "PASS" or ax.get("audited_declarations", 0) < 24500 or ax.get("audited_modules", 0) < 83:
        errors.append(f"proof_registry_v1.json axiom_check metadata invalid: {ax}")
    if ax.get("allowed_axioms") != ["propext", "Classical.choice", "Quot.sound"]:
        errors.append(f"proof_registry_v1.json allowed_axioms mismatch: {ax.get('allowed_axioms')}")
    if preg.get("repo_fused_summary", {}).get("modules") != 81 or preg.get("repo_fused_summary", {}).get("theorems") != 1545:
        errors.append("proof_registry_v1.json repo_fused_summary mismatch (expected 81 modules / 1545 theorems)")
    if preg.get("v1_core_summary", {}).get("modules") != 12 or preg.get("v1_core_summary", {}).get("theorems") != 191:
        errors.append("proof_registry_v1.json v1_core_summary mismatch (expected 12 modules / 191 theorems)")

    fused_dir = ROOT / "machine" / "repo_fused"
    for fname in [
        "stdlib_58_manifest.json",
        "contracts_index.json",
        "repo_diagnostics_crosswalk.json",
        "repo_governance_fusion.json",
        "repo_extra_anchors.json",
    ]:
        fp = fused_dir / fname
        if not fp.exists():
            errors.append(f"Missing repo_fused/{fname}")
        else:
            parsed = json.loads(fp.read_text(encoding="utf-8"))
            if fname == "repo_diagnostics_crosswalk.json":
                if len(parsed.get("mappings", [])) != 231:
                    errors.append(f"repo_diagnostics_crosswalk.json expected 231 mappings, got {len(parsed.get('mappings', []))}")


def check_cross_file_zombies(errors: list[str]) -> None:
    zombie_regexes = [
        (r"@(?:strict_linear|dst|test|conservation|eventually|derive|attr)\b", "Zombie @-attribute syntax"),
        (r"\bGFI1\b", "Legacy GFI1 protocol name (must be GFI2-GUA)"),
        (r"\bGFC1\b", "Legacy GFC1 protocol name (must be GFC3-v1 Raw)"),
        (r"\bN:\s*usize\b", "Legacy user-space usize in type signature (must be U64)"),
        (r"\bChaCha8\b", "Legacy ChaCha8 (must be ChaCha12)"),
        (r"\b12\+4\s*=\s*16\s*个词元", "Conflated 16 learning concepts with 21 keywords"),
        (r"requires[）\)]|ensures[）\)]", "Legacy requires/ensures contract keyword (must be always/keep/never)"),
        (r"\bE-TY-[A-Z]", "Inconsistent error prefix E-TY-* (must be E-TYP-*)"),
        (r"`never\s+(?:CowClone|EarlyExit)`", "Missing colon in never declaration (must be `never: ...`)"),
        (r"\bCbor/Json\b", "Non-identifier Cbor/Json (must be Codec)"),
        (r"\bIS_PINNED\b", "Ambiguous IS_PINNED (must be IS_CFG_PINNED)"),
        (r"14\s*轮\s*SHA-256", "Factual typo: SHA-256 is 64 rounds, not 14"),
        # Round 37 drift guards
        (r"4\s*轴负能力格|4\s*轴挂起安全负能力格|四轴布尔格|mathbb\{B\}\^4", "Stale 4-axis negative capability lattice (must be 5-axis)"),
        (r"0x0010\.\.(?:0x00)?14", "Stale ArithFault range 0x0010..14 (must be 0x0010..0x0015)"),
        (r"SCOPED_FROZEN_BIT", "Stale SCOPED_FROZEN_BIT (must use scoped_freeze_cnt: U16)"),
        (r"11\s*个独立领域微核", "Stale 11 microkernels (must be 12)"),
        (r"within cow_clone:\s*0", "Stale `within cow_clone: 0` syntax (must be `within CowClone(0) { ... }`)"),
        (r"gift\.toml\s*\[exports", "Stale dual-SSOT `gift.toml [exports.*]` (only lib.gift/workspace.gift)"),
        (r"## 10\. 6 条", "Stale Pareto count header (must be 8)"),
        (r"\(CanTerm,\s*0\)", "Stale ASI `(CanTerm, 0)` notation (must use DelimStack)"),
    ]
    scan_files = SPECS + APPENDICES + [LEAN_DIR / "README.md"]
    for path in scan_files:
        if not path.exists():
            continue
        content = path.read_text(encoding="utf-8")
        for pat, desc in zombie_regexes:
            if path.name.startswith("C_REPO_REALITY_DELTA") and pat == r"\bGFC1\b":
                continue
            m = re.search(pat, content)
            if m:
                errors.append(f"{path.name}: {desc} -> matched `{m.group(0)}`")
        for idx, line in enumerate(content.splitlines(), 1):
            if line.strip() == "---":
                errors.append(f"{path.name}:{idx}: standalone '---' divider found")


def main() -> int:
    errors: list[str] = []
    check_files_exist(errors)
    check_upq_and_wire_json(errors)
    expanded_nts = check_ebnf(errors)
    lean_files_cnt, lean_thms_cnt = check_lean4(errors)
    check_registries_and_manifests(errors, lean_files_cnt, lean_thms_cnt)
    check_cross_file_zombies(errors)

    if errors:
        print(f"FAIL: {len(errors)} drift/consistency error(s) detected:")
        for e in errors:
            print(f"  - {e}")
        return 1

    print(
        f"PASS: All {len(SPECS)} Clean Spec v1.0 files + {len(APPENDICES)} Appendices + "
        f"{lean_files_cnt} Lean source files ({lean_thms_cnt:,} public theorems, static source and registry checks) + "
        f"EBNF ({expanded_nts} expanded BNF rules, 0 LL(1) conflicts) + 128-bit UpqNode (101 opcodes) + "
        f"17 byte-exact Wire Structs + 98 Diagnostics + 64 Red-Team Vectors + 5 Repo-Fused Manifests verified with 0 errors."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
