#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""L2.5 Translation-Validation / Rust-to-Lean TCB Cross-Equivalence Verifier.

Mechanically extracts wire constants, opcodes, bitmasks, and domain-separation
tags from BOTH:
  - Rust TCB sources:
      * crates/gift-tcb-core/src/gfc3.rs
      * tcb/gift-verdict-mux/src/lib.rs
  - Lean 4.36.0 equivalence bridge:
      * proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean

Asserts 100% cross-language constant identity and zero forbidden Lean axioms/
escapes, exiting 0 iff zero drift. Pure Python 3 stdlib.
"""

from __future__ import annotations

import argparse
import ast
import json
import re
import sys
from pathlib import Path
from typing import Dict, List, Tuple, Union

Value = Union[int, bytes]

RUST_GFC3_REL = Path("crates/gift-tcb-core/src/gfc3.rs")
RUST_MUX_REL = Path("tcb/gift-verdict-mux/src/lib.rs")
LEAN_EQUIV_REL = Path("proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean")

REQUIRED_THEOREMS = (
    "rust_gfc3_header_len_exact",
    "rust_mk_mask_covers_all_12_bits",
    "rust_verdict_mux_fail_closed_on_missing_bit",
    "rust_cert_binding_injective_on_prefix_and_vc",
)

FORBIDDEN_LEAN_TOKENS = ("sorry", "admit", "axiom", "unsafe", "partial")


def parse_rust_int_literal(expr: str, known: Dict[str, int]) -> int:
    cleaned = expr.strip().rstrip(";")
    if cleaned in known:
        return known[cleaned]
    cleaned_num = re.sub(r"(?:u8|u16|u32|u64|usize|i64)$", "", cleaned).replace("_", "")
    return int(cleaned_num, 0)


def parse_rust_byte_string(raw_literal: str) -> bytes:
    """Parse a Rust byte string literal like b"GFC3RAW\\0" into bytes."""
    s = raw_literal.strip()
    if s.startswith("*"):
        s = s[1:].strip()
    if not (s.startswith('b"') and s.endswith('"')):
        raise ValueError(f"Expected Rust byte string literal, got: {raw_literal!r}")
    inner = s[2:-1]
    # Decode standard escapes (\0, \n, \r, \t, \\, \", \xNN)
    py_expr = 'b"' + inner.replace(r"\0", r"\x00") + '"'
    val = ast.literal_eval(py_expr)
    if not isinstance(val, bytes):
        raise ValueError(f"Failed to parse bytes from {raw_literal!r}")
    return val


def extract_rust_gfc3(src: str) -> Dict[str, Value]:
    out: Dict[str, Value] = {}
    ints: Dict[str, int] = {}

    int_const_names = [
        "GFC3_HEADER_LEN",
        "GFC3_VERSION",
        "GFC3_FLAG_REQ_ANTI_TAUT",
        "GFC3_ALLOWED_FLAGS_MASK",
        "GFC3_MAX_PAYLOAD_LEN",
        "CLAUSE_FLAG_IS_PREMISE",
        "OP_RUP_ADD",
        "OP_EQ_CHAIN",
        "OP_ADT_RULE",
        "OP_FARKAS_I256",
        "OP_ANTI_TAUT",
        "OP_DEL",
        "OP_EXT_CALL",
        "OP_RES_CONS",
    ]
    for name in int_const_names:
        m = re.search(
            rf"pub\s+const\s+{re.escape(name)}\s*:\s*(?:usize|u8|u16|u32|u64)\s*=\s*([^;]+);",
            src,
        )
        if not m:
            raise RuntimeError(f"Missing Rust const {name} in {RUST_GFC3_REL}")
        val = parse_rust_int_literal(m.group(1), ints)
        ints[name] = val
        out[name] = val

    # Magic bytes
    m_magic = re.search(
        r'pub\s+const\s+GFC3_MAGIC\s*:\s*\[u8;\s*8\]\s*=\s*(\*?b"[^"]*")\s*;',
        src,
    )
    if not m_magic:
        raise RuntimeError(f"Missing Rust const GFC3_MAGIC in {RUST_GFC3_REL}")
    out["GFC3_MAGIC"] = parse_rust_byte_string(m_magic.group(1))

    # Header prefix length from `pub fn prefix_bytes(&self) -> [u8; 16]`
    m_pfx = re.search(r"pub\s+fn\s+prefix_bytes\s*\(&self\)\s*->\s*\[u8;\s*(\d+)\]", src)
    if not m_pfx:
        raise RuntimeError(f"Missing prefix_bytes([u8; N]) in {RUST_GFC3_REL}")
    out["HEADER_PREFIX_LEN"] = int(m_pfx.group(1))

    # Payload SHA-256 length from `pub payload_sha256: [u8; 32]`
    m_sha = re.search(r"pub\s+payload_sha256\s*:\s*\[u8;\s*(\d+)\]", src)
    if not m_sha:
        raise RuntimeError(f"Missing payload_sha256: [u8; N] in {RUST_GFC3_REL}")
    out["PAYLOAD_SHA256_LEN"] = int(m_sha.group(1))

    # Domain tags from hash functions
    fn_domain_tags = [
        ("compute_cert_sha256", "GFC3_CERT_DOMAIN_TAG"),
        ("compute_vc_sha256", "GFC3_VC_DOMAIN_TAG"),
        ("compute_target_sha256", "GFC3_TARGET_DOMAIN_TAG"),
        ("compute_ext_witness_digest", "GFC3_EXT_DOMAIN_TAG"),
    ]
    for fn_name, key in fn_domain_tags:
        m_fn = re.search(
            rf"pub\s+fn\s+{re.escape(fn_name)}\b[\s\S]*?h\.update\(\s*(b\"[^\"]*\")\s*\)\s*;",
            src,
        )
        if not m_fn:
            raise RuntimeError(f"Missing domain tag in {fn_name} in {RUST_GFC3_REL}")
        out[key] = parse_rust_byte_string(m_fn.group(1))

    return out


def extract_rust_mux(src: str) -> Dict[str, Value]:
    out: Dict[str, Value] = {}
    ints: Dict[str, int] = {}

    int_const_names = [
        "MK_VALID_MASK",
        "MK_RESV_MASK",
        "EXT_VALID_MASK",
        "EXT_RESV_MASK",
        "CORE_BIT",
        "ALL_GATES_MASK",
    ]
    for name in int_const_names:
        m = re.search(
            rf"(?:pub\s+)?const\s+{re.escape(name)}\s*:\s*(?:u8|u16|u32|u64|usize)\s*=\s*([^;]+);",
            src,
        )
        if not m:
            raise RuntimeError(f"Missing Rust const {name} in {RUST_MUX_REL}")
        val = parse_rust_int_literal(m.group(1), ints)
        ints[name] = val
        out[name] = val

    m_tag = re.search(
        r'(?:pub\s+)?const\s+MUX_DOMAIN_TAG\s*:\s*&\[u8\]\s*=\s*(b"[^"]*")\s*;',
        src,
    )
    if not m_tag:
        raise RuntimeError(f"Missing Rust const MUX_DOMAIN_TAG in {RUST_MUX_REL}")
    out["MUX_DOMAIN_TAG"] = parse_rust_byte_string(m_tag.group(1))

    return out


def strip_lean_comments(src: str) -> str:
    # Remove nested /- ... -/ block comments and -- line comments
    no_block = re.sub(r"/-.*?-/", "", src, flags=re.DOTALL)
    no_line = re.sub(r"--[^\n]*", "", no_block)
    return no_line


def extract_lean_defs(src: str) -> Dict[str, Value]:
    out: Dict[str, Value] = {}
    clean = strip_lean_comments(src)

    # Scalar integer defs: `def NAME : (Nat|UInt8|UInt16|UInt32|UInt64) := VALUE`
    for m in re.finditer(
        r"\bdef\s+([A-Z0-9_]+)\s*:\s*(?:Nat|UInt8|UInt16|UInt32|UInt64)\s*:=\s*(0x[0-9A-Fa-f]+|\d+)\b",
        clean,
    ):
        out[m.group(1)] = int(m.group(2), 0)

    # Byte list defs: `def NAME : List UInt8 := [0x47, ...]`
    for m in re.finditer(
        r"\bdef\s+([A-Z0-9_]+)\s*:\s*List\s+UInt8\s*:=\s*\[([^\]]+)\]",
        clean,
        flags=re.DOTALL,
    ):
        raw_items = [tok.strip() for tok in m.group(2).split(",") if tok.strip()]
        out[m.group(1)] = bytes(int(tok, 0) for tok in raw_items)

    return out


def audit_lean_hygiene(src: str) -> List[str]:
    errors: List[str] = []
    clean = strip_lean_comments(src)
    for tok in FORBIDDEN_LEAN_TOKENS:
        if re.search(rf"\b{tok}\b", clean):
            errors.append(f"Forbidden Lean token `{tok}` found in {LEAN_EQUIV_REL}")
    for thm in REQUIRED_THEOREMS:
        if not re.search(rf"\btheorem\s+{re.escape(thm)}\b", clean):
            errors.append(f"Missing required Lean theorem `{thm}` in {LEAN_EQUIV_REL}")
    return errors


def format_val(v: Value) -> str:
    if isinstance(v, bytes):
        return f"{v!r} (len={len(v)})"
    return f"{v} (0x{v:X})"


def run_verification(root: Path) -> Tuple[bool, Dict[str, object]]:
    gfc3_src = (root / RUST_GFC3_REL).read_text(encoding="utf-8")
    mux_src = (root / RUST_MUX_REL).read_text(encoding="utf-8")
    lean_src = (root / LEAN_EQUIV_REL).read_text(encoding="utf-8")

    rust_gfc3 = extract_rust_gfc3(gfc3_src)
    rust_mux = extract_rust_mux(mux_src)
    lean_defs = extract_lean_defs(lean_src)

    # (label, rust_source_dict, rust_key, lean_key)
    mappings: List[Tuple[str, Dict[str, Value], str, str]] = [
        ("gfc3.magic", rust_gfc3, "GFC3_MAGIC", "GFC3_RAW_MAGIC"),
        ("gfc3.version", rust_gfc3, "GFC3_VERSION", "GFC3_VERSION"),
        ("gfc3.flag_req_anti_taut", rust_gfc3, "GFC3_FLAG_REQ_ANTI_TAUT", "GFC3_FLAG_REQ_ANTI_TAUT"),
        ("gfc3.allowed_flags_mask", rust_gfc3, "GFC3_ALLOWED_FLAGS_MASK", "GFC3_ALLOWED_FLAGS_MASK"),
        ("gfc3.max_payload_len", rust_gfc3, "GFC3_MAX_PAYLOAD_LEN", "GFC3_MAX_PAYLOAD_LEN"),
        ("gfc3.clause_flag_is_premise", rust_gfc3, "CLAUSE_FLAG_IS_PREMISE", "CLAUSE_FLAG_IS_PREMISE"),
        ("gfc3.header_prefix_len", rust_gfc3, "HEADER_PREFIX_LEN", "HEADER_PREFIX_LEN"),
        ("gfc3.payload_sha256_len", rust_gfc3, "PAYLOAD_SHA256_LEN", "PAYLOAD_SHA256_LEN"),
        ("gfc3.container_header_len", rust_gfc3, "GFC3_HEADER_LEN", "CONTAINER_HEADER_LEN"),
        ("gfc3.op_rup_add", rust_gfc3, "OP_RUP_ADD", "OP_RUP_ADD"),
        ("gfc3.op_eq_chain", rust_gfc3, "OP_EQ_CHAIN", "OP_EQ_CHAIN"),
        ("gfc3.op_adt_rule", rust_gfc3, "OP_ADT_RULE", "OP_ADT_RULE"),
        ("gfc3.op_farkas_i256", rust_gfc3, "OP_FARKAS_I256", "OP_FARKAS_I256"),
        ("gfc3.op_anti_taut", rust_gfc3, "OP_ANTI_TAUT", "OP_ANTI_TAUT"),
        ("gfc3.op_del", rust_gfc3, "OP_DEL", "OP_DEL"),
        ("gfc3.op_ext_call", rust_gfc3, "OP_EXT_CALL", "OP_EXT_CALL"),
        ("gfc3.op_res_cons", rust_gfc3, "OP_RES_CONS", "OP_RES_CONS"),
        ("gfc3.cert_domain_tag", rust_gfc3, "GFC3_CERT_DOMAIN_TAG", "GFC3_CERT_DOMAIN_TAG"),
        ("gfc3.vc_domain_tag", rust_gfc3, "GFC3_VC_DOMAIN_TAG", "GFC3_VC_DOMAIN_TAG"),
        ("gfc3.target_domain_tag", rust_gfc3, "GFC3_TARGET_DOMAIN_TAG", "GFC3_TARGET_DOMAIN_TAG"),
        ("gfc3.ext_domain_tag", rust_gfc3, "GFC3_EXT_DOMAIN_TAG", "GFC3_EXT_DOMAIN_TAG"),
        ("mux.mk_all_12_mask", rust_mux, "MK_VALID_MASK", "MK_ALL_12_MASK"),
        ("mux.mk_resv_mask", rust_mux, "MK_RESV_MASK", "MK_RESV_MASK"),
        ("mux.ext_valid_mask", rust_mux, "EXT_VALID_MASK", "EXT_VALID_MASK"),
        ("mux.ext_resv_mask", rust_mux, "EXT_RESV_MASK", "EXT_RESV_MASK"),
        ("mux.core_bit", rust_mux, "CORE_BIT", "CORE_BIT"),
        ("mux.all_gates_mask", rust_mux, "ALL_GATES_MASK", "ALL_GATES_MASK"),
        ("mux.domain_tag", rust_mux, "MUX_DOMAIN_TAG", "MUX_DOMAIN_TAG"),
    ]

    checks: List[Dict[str, object]] = []
    drift: List[str] = []

    for label, rdict, rkey, lkey in mappings:
        if rkey not in rdict:
            drift.append(f"{label}: missing Rust key {rkey}")
            continue
        if lkey not in lean_defs:
            drift.append(f"{label}: missing Lean def {lkey}")
            continue
        rval = rdict[rkey]
        lval = lean_defs[lkey]
        matched = rval == lval
        checks.append(
            {
                "check": label,
                "rust_symbol": rkey,
                "lean_symbol": lkey,
                "value": format_val(rval),
                "match": matched,
            }
        )
        if not matched:
            drift.append(
                f"{label}: DRIFT Rust {rkey}={format_val(rval)} != Lean {lkey}={format_val(lval)}"
            )

    hygiene_errors = audit_lean_hygiene(lean_src)
    drift.extend(hygiene_errors)

    ok = len(drift) == 0 and len(checks) == len(mappings)
    report: Dict[str, object] = {
        "status": "PASS" if ok else "FAIL",
        "checks_total": len(mappings),
        "checks_passed": sum(1 for c in checks if c["match"]),
        "required_theorems": list(REQUIRED_THEOREMS),
        "drift": drift,
        "checks": checks,
    }
    return ok, report


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify L2.5 Rust-to-Lean TCB constant equivalence."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory.",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON report.",
    )
    args = parser.parse_args()

    ok, report = run_verification(args.root)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(
            f"[L2.5 TCB Rust-to-Lean Equivalence] {report['status']} "
            f"({report['checks_passed']}/{report['checks_total']} constants identical)"
        )
        for item in report["checks"]:  # type: ignore[union-attr]
            mark = "OK" if item["match"] else "DRIFT"
            print(
                f"  [{mark}] {item['check']:28s} "
                f"Rust({item['rust_symbol']}) == Lean({item['lean_symbol']}) = {item['value']}"
            )
        print(
            f"  [OK] Lean hygiene: 0 forbidden tokens ({', '.join(FORBIDDEN_LEAN_TOKENS)}), "
            f"{len(REQUIRED_THEOREMS)}/{len(REQUIRED_THEOREMS)} required theorems present"
            if not report["drift"]
            else f"  [FAIL] Drift / hygiene errors ({len(report['drift'])}):"  # type: ignore[arg-type]
        )
        for err in report["drift"]:  # type: ignore[union-attr]
            print(f"    - {err}")

    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
