# Gift 0.1.0 — Polyglot Repository Migration Guide (English)

> **Document Class**: Diataxis How-To Guide (Native English) | **Normative Spec**: [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md) | **CLI Reference**: [`analysis_and_interop.md`](../reference/cli/analysis_and_interop.md)

This guide demonstrates how to migrate an existing **Rust, Go, TypeScript, Python, or C/C++** repository incrementally into Gift using the four-step lifting and synchronization loop:

```text
lift-repo -> holes-triage -> compare-repo -> sync-upstream
```

All four commands emit canonical `gift.cli.envelope.v1` JSON envelopes with `--json`, use integer basis points (`0..=10000`, zero floating-point arithmetic), and serialize keys deterministically via `BTreeMap`/`BTreeSet`.

---

## Step 1 — 3-Zone Static Scan & Initial Lift (`giftc lift-repo`)

`giftc lift-repo` scans a foreign repository offline—with **zero foreign code execution** (never running `build.rs`, proc macros, `setup.py`, `postinstall`, or foreign compilers)—partitions files into Gift's 3 Zones, computes a bottom-up topological `migration_order`, and lifts Zone A/B files into `.gift` skeletons under `--out`:

* **`ZoneAPureCore`**: Pure computational logic with no I/O or FFI/unsafe signals (highest lifting readiness).
* **`ZoneBIoPort`**: Modules with network, filesystem, clock, DB, HTTP, or async I/O signals (lifted toward typed `port` contracts).
* **`ZoneCFfiFirewall`**: Modules containing `unsafe`, `extern "C"`, raw pointers, `asm!`, `cgo`, `ctypes`, or manual heap allocation (left behind the Zone C FFI firewall; not lifted into Zone A/B).

```bash
giftc lift-repo ./legacy_payments --out ./lifted_gift --json
```

### Real JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "lift-repo",
  "data": {
    "root_label": "./legacy_payments",
    "total_files": 3,
    "total_loc": 284,
    "zone_a_files": 1,
    "zone_b_files": 1,
    "zone_c_files": 1,
    "lang_counts": {
      "C/C++": 1,
      "Go": 1,
      "Rust": 1
    },
    "units": [
      {
        "rel_path": "core/fee_calc.rs",
        "lang": "Rust",
        "zone": "ZoneAPureCore",
        "loc": 92,
        "fn_count": 4,
        "io_signals": [],
        "unsafe_or_ffi_signals": [],
        "imports": [],
        "readiness_score_bps": 10000
      },
      {
        "rel_path": "gateway/settlement.go",
        "lang": "Go",
        "zone": "ZoneBIoPort",
        "loc": 118,
        "fn_count": 5,
        "io_signals": [
          "net/http",
          "database/sql"
        ],
        "unsafe_or_ffi_signals": [],
        "imports": [
          "core/fee_calc"
        ],
        "readiness_score_bps": 6750
      },
      {
        "rel_path": "native/hmac_ffi.c",
        "lang": "Cpp",
        "zone": "ZoneCFfiFirewall",
        "loc": 74,
        "fn_count": 2,
        "io_signals": [],
        "unsafe_or_ffi_signals": [
          "extern \"C\"",
          "malloc"
        ],
        "imports": [],
        "readiness_score_bps": 2000
      }
    ],
    "migration_order": [
      "core/fee_calc.rs",
      "gateway/settlement.go",
      "native/hmac_ffi.c"
    ]
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`lift-repo`)

* `0`: Scan succeeded and Zone A/B `.gift` files were written to `--out` (if provided).
* `1`: Scan failure, unsafe relative path, symlink refusal, or file I/O error (`E-LIFT-REPO-SCAN`, `E-LIFT-REPO-PATH`, `E-IO-*`).
* `2`: Missing `<repo_dir>` or unknown CLI flag (`E-LIFT-REPO-ARGS`).

---

## Step 2 — Deterministic Hole Triage (`giftc holes-triage`)

Whenever the lifter encounters syntax or semantics outside its decidable subset, it obeys **Zero Silent Drop**: it emits an explicit `decide("LIFT-HOLE ...")` hole identified by a content-addressed `HoleId` (`H-<32-hex>`, derived via domain-separated SHA-256 over `(rel_path, symbol_name, normalized_subtree, ordinal)` so line shifts and comments never invalidate hole IDs).

`giftc holes-triage` deterministically ranks large backlogs (hundreds of holes) using pure integer scoring:

```text
priority_score = tier_base_score
               + min(call_graph_fan_in, 100_000) * 1_000
               + min(dynamic_coverage_heat, 100_000) * 100
```

Where `Tier0Critical = 3_000_000_000`, `Tier1ControlFlow = 2_000_000_000`, and `Tier2Diagnostic = 1_000_000_000`.

### Real Input Payload (`holes.json`)

```json
{
  "holes": [
    {
      "hole_id": "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1",
      "rel_path": "core/fee_calc.rs",
      "symbol": "compute_tiered_fee",
      "risk_tier": "Tier0Critical",
      "call_graph_fan_in": 48,
      "dynamic_coverage_heat": 9200,
      "summary": "Unbounded integer multiplication requires checked_mul invariant"
    },
    {
      "hole_id": "H-9d2e7c1a5b8f0e3d6a4c2b9f1e7d3a50",
      "rel_path": "gateway/settlement.go",
      "symbol": "retry_dispatch",
      "risk_tier": "Tier1ControlFlow",
      "call_graph_fan_in": 12,
      "dynamic_coverage_heat": 3400,
      "summary": "defer/recover control flow requires explicit Outcome<T, E> mapping"
    }
  ]
}
```

Rank the top holes:

```bash
giftc holes-triage holes.json --top 10 --json
```

### Real JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "holes-triage",
  "data": [
    {
      "rank": 1,
      "priority_score": 3000968000,
      "hole_id": "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1",
      "rel_path": "core/fee_calc.rs",
      "symbol": "compute_tiered_fee",
      "risk_tier": "Tier0Critical",
      "call_graph_fan_in": 48,
      "dynamic_coverage_heat": 9200,
      "summary": "Unbounded integer multiplication requires checked_mul invariant"
    },
    {
      "rank": 2,
      "priority_score": 2000352000,
      "hole_id": "H-9d2e7c1a5b8f0e3d6a4c2b9f1e7d3a50",
      "rel_path": "gateway/settlement.go",
      "symbol": "retry_dispatch",
      "risk_tier": "Tier1ControlFlow",
      "call_graph_fan_in": 12,
      "dynamic_coverage_heat": 3400,
      "summary": "defer/recover control flow requires explicit Outcome<T, E> mapping"
    }
  ],
  "diagnostics": []
}
```

### Expected Exit Codes (`holes-triage`)

* `0`: Triage ranking succeeded.
* `1`: File read error or invalid JSON payload (`E-IO-READ`, `E-HOLES-TRIAGE-JSON`).
* `2`: Missing `<holes_json>`, `--top 0` / non-integer `--top`, or unknown CLI flag (`E-HOLES-TRIAGE-ARGS`).

---

## Step 3 — Differential Shadow Verification (`giftc compare-repo`)

After closing the highest-priority `decide` holes in `.gift` and compiling to Rust-0, run offline corpus replay or shadow traffic against both the legacy implementation and the lifted Gift/Rust-0 implementation, then score the results with `giftc compare-repo`.

Each case is classified into one of three mutually exclusive outcomes:

1. **`ExactMatch`**: Legacy and Gift/Rust-0 produce identical outputs with no crash or static rejection.
2. **`StaticDefectCatch`**: Legacy panicked, overflowed, or corrupted state while Gift statically prevented or rejected the defect under one of the 7 canonical `DefectCategory` classes (`IntegerOverflow`, `OutOfBoundsAccess`, `UnhandledStateTransition`, `NullOrNilDereference`, `NonDeterministicIteration`, `UnboundedResourceGrowth`, `UnsafeFfiBoundary`).
3. **`BehavioralDivergence`**: Outputs disagree without a documented static defect catch (or Gift rejected a valid legacy input). Any divergence sets `verdict_pass = false` and exits `1`.

### Real Input Payload (`shadow_corpus.json`)

```json
{
  "project_name": "legacy_payments",
  "cases": [
    {
      "case_id": "PAY-001",
      "domain": "fee_calc",
      "input_summary": "amount=10000, tier=2",
      "legacy_output": "Ok(125)",
      "gift_rust0_output": "Ok(125)",
      "legacy_panicked_or_errored": false,
      "gift_rejected_statically": false,
      "defect_caught": null
    },
    {
      "case_id": "PAY-002",
      "domain": "fee_calc",
      "input_summary": "amount=i64::MAX, tier=3",
      "legacy_output": "panic: attempt to multiply with overflow",
      "gift_rust0_output": "Fail(overflow_rejected_statically)",
      "legacy_panicked_or_errored": true,
      "gift_rejected_statically": true,
      "defect_caught": "IntegerOverflow"
    }
  ],
  "metrics": {
    "legacy_loc": 284,
    "gift_loc": 142,
    "legacy_tokens": 1920,
    "gift_tokens": 1080,
    "legacy_branches": 36,
    "gift_branches": 18
  }
}
```

Evaluate the shadow corpus:

```bash
giftc compare-repo shadow_corpus.json --json
```

### Real JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "compare-repo",
  "data": {
    "project_name": "legacy_payments",
    "total_cases": 2,
    "exact_match_cases": 1,
    "static_defect_catches": 1,
    "behavioral_divergences": 0,
    "equivalence_bps": 10000,
    "defects_by_category": {
      "IntegerOverflow": 1
    },
    "metrics": {
      "legacy_loc": 284,
      "gift_loc": 142,
      "legacy_tokens": 1920,
      "gift_tokens": 1080,
      "legacy_branches": 36,
      "gift_branches": 18
    },
    "divergence_ids": [],
    "verdict_pass": true
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`compare-repo`)

* `0`: `verdict_pass == true` (zero unexplained behavioral divergences).
* `1`: `verdict_pass == false` (`E-COMPARE-REPO-DIVERGENCE`), unreadable file, or malformed JSON (`E-COMPARE-REPO-JSON`).
* `2`: Missing `<corpus_json>` or unknown CLI flag (`E-COMPARE-REPO-ARGS`).

---

## Step 4 — 3-Way Upstream Semantic Synchronization (`giftc sync-upstream`)

During a Strangler Fig migration, the legacy upstream repository continues receiving commits while engineers resolve `decide` holes in the lifted `.gift` workspace. `giftc sync-upstream` performs a deterministic symbol-level 3-way merge against `gift-lift.lock.json` (`schema: "gift-lift-lock-v1"`):

| Symbol State | `MergeAction` | Behavior |
| :--- | :--- | :--- |
| Upstream unchanged | `KeepHuman` | Preserves human `.gift` edits and all resolved `HoleId`s. |
| Upstream changed, human untouched | `FastForwardUpstream` | Advances lockfile to the newly lifted upstream hash. |
| Upstream changed **and** human edited | `ConflictPendingReview` (`E-SYNC-CONFLICT`) | Downgrades **only** the conflicting symbol; retains base lock entry until reviewed; exits `1`. |
| Upstream deleted | `ArchiveDeleted` | Removes deleted symbol from active lockfile and increments `archived_deleted_count`. |

### Real Input Payload (`sync_manifest.json`)

```json
{
  "lockfile": {
    "schema": "gift-lift-lock-v1",
    "upstream_commit": "a1b2c3d4",
    "symbols": {
      "core/fee_calc.rs::compute_tiered_fee": {
        "rel_path": "core/fee_calc.rs",
        "symbol": "compute_tiered_fee",
        "upstream_ast_hash": "1111aaaa",
        "base_gift_hash": "2222bbbb",
        "resolved_holes": [
          "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1"
        ]
      }
    }
  },
  "upstream_commit": "e5f60718",
  "human_symbols": {
    "core/fee_calc.rs::compute_tiered_fee": {
      "current_gift_hash": "3333cccc",
      "resolved_holes": [
        "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1"
      ]
    }
  },
  "upstream_symbols": {
    "core/fee_calc.rs::compute_tiered_fee": {
      "rel_path": "core/fee_calc.rs",
      "symbol": "compute_tiered_fee",
      "upstream_ast_hash": "1111aaaa",
      "lifted_gift_hash": "2222bbbb"
    }
  }
}
```

Run the 3-way merge and write the updated canonical lockfile:

```bash
giftc sync-upstream sync_manifest.json --out-lock ./gift-lift.lock.json --json
```

### Real JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "sync-upstream",
  "data": {
    "from_commit": "a1b2c3d4",
    "to_commit": "e5f60718",
    "actions": {
      "core/fee_calc.rs::compute_tiered_fee": "KeepHuman"
    },
    "downgraded_symbols": [],
    "added_upstream_symbols": [],
    "kept_human_count": 1,
    "fast_forwarded_count": 0,
    "conflict_count": 0,
    "archived_deleted_count": 0,
    "updated_lockfile": {
      "schema": "gift-lift-lock-v1",
      "upstream_commit": "e5f60718",
      "symbols": {
        "core/fee_calc.rs::compute_tiered_fee": {
          "rel_path": "core/fee_calc.rs",
          "symbol": "compute_tiered_fee",
          "upstream_ast_hash": "1111aaaa",
          "base_gift_hash": "3333cccc",
          "resolved_holes": [
            "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1"
          ]
        }
      }
    }
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`sync-upstream`)

* `0`: Clean 3-way merge (`conflict_count == 0`).
* `1`: One or more symbols hit `ConflictPendingReview` (`E-SYNC-UPSTREAM-CONFLICT`), symlink refusal (`E-SYNC-UPSTREAM-PATH`), or I/O/JSON error.
* `2`: Missing `<sync_manifest_json>`, missing `--out-lock` value, or unknown CLI flag (`E-SYNC-UPSTREAM-ARGS`).

---

## Honest Boundaries & Security Guarantees

Gift enforces strict honesty about what `v0.1.0` lifting can and cannot prove (normative contract: [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)):

### 1. `v0.1.0` Prototype Scope vs. Production Frontends

The `v0.1.0` scanner and lifter (`p1_repo_lifter_scanner.rs`, `p1_ast_semantic_lifter.rs`) are **zero-external-dependency, `#![forbid(unsafe_code)]` Tier 1 lexical/structural prototypes**. They do **not** run preprocessor macro expansion, full static type inference, trait/interface resolution, cross-TU symbol binding, pointer alias analysis, or SSA reconstruction. Planned production frontends adopt mature compiler ecosystems (`syn` + `ra_ap_hir` for Rust, `libclang` for C/C++, `go/types` + `go/ssa` for Go, `oxc` + `tsc` for TypeScript, `ruff` + `pyright` for Python).

### 2. Four-Tier Capability & Anti-Proof-Laundering Matrix

| Tier | Scope | Output | Evidence Cap | Release Gate Rule |
| :--- | :--- | :--- | :---: | :--- |
| **Tier 0** | Pure deterministic value subset (no `unsafe`, bounded loops, decidable arithmetic) | Complete `.gift` with `0` open holes | `Proven` | Requires `giftc check` + Wall 2 (`GFC1` + `rust0_ast_verifier`). |
| **Tier 1** | General business/system code with implicit invariants or I/O | `.gift` skeleton + explicit `decide("LIFT-HOLE ...")` | `UnverifiedHole` (`Draft`) | Blocked from release until holes are closed and verified. |
| **Tier 2** | Closed holes validated via dual-track shadow execution (`compare-repo`) | Closed `.gift` + shadow scorecard | `Dst` | **Never** promoted to `Proven` from finite shadow corpora alone. |
| **Tier 3** | `asm!`, custom allocators, UB-dependent C/C++, `cgo`, `ctypes`, `eval`, MMIO | Thin host implementation + Gift `port` + `FfiErrorCode` firewall | `Trust` (`Guarded`) | Permanently isolated in Zone C and listed in the TCB audit ledger. |

### 3. Five-Language Hard Boundaries

| Language | Constructs That Cannot Be Losslessly Auto-Lifted | Default Placement |
| :--- | :--- | :--- |
| **Rust** | Unexpanded `macro_rules!`/`proc-macro`, `unsafe`, raw pointers, `Pin`/`UnsafeCell`, atomic `Ordering`, HRTB, `GlobalAlloc`, `asm!`, `extern "C"` | Macros/complex traits -> `decide()` hole; `unsafe`/`asm!`/FFI -> **Zone C** |
| **Go** | Implicit `goroutine`/`channel` races, `any`/`reflect`, `unsafe.Pointer`/`uintptr`, `cgo`, `init()` order, `defer`/`panic`/`recover` | Reflection/non-local control flow -> `decide()` hole; `unsafe`/`cgo` -> **Zone C** |
| **TypeScript** | `any`, unchecked `as unknown as T`, prototype mutation, `Proxy`/`Reflect`, IEEE-754 `NaN`/`-0` coercion, `eval`/`new Function`, N-API addons | `any`/dynamic dispatch -> `decide()` hole; `eval`/N-API -> **Zone C** |
| **Python** | Dynamic typing, monkey patching, metaclasses, `__getattr__` hooks, `eval`/`exec`/`importlib`, C-API/`ctypes`/`cffi`, GIL assumptions | Missing types/dynamic dispatch -> `decide()` hole; `eval`/C-API -> **Zone C** |
| **C / C++** | Preprocessor conditionals/token pasting, pointer aliasing/type punning, UB (signed overflow, OOB, uninit reads), templates, exceptions, `setjmp`/`longjmp` | Pure deterministic subset -> Tier 1; UB/pointer arithmetic/C-ABI -> **Zone C** |

### 4. Untrusted Repository Security Contract

* **Zero foreign execution**: No target build scripts, macros, or hooks are ever executed.
* **Path traversal & symlink protection**: Relative paths containing `..`, `\`, NUL bytes, or leading `/` are rejected; outputs are verified to remain inside the canonicalized `--out` root; symlinks are rejected via `symlink_metadata`.
* **Fail-closed resource quotas**: On-disk scanner enforces `MAX_SCAN_DEPTH = 32`, `MAX_FILE_BYTES = 2 MiB`, `MAX_TOTAL_BYTES = 128 MiB`, `MAX_FILES = 10,000`, and 8 KiB NUL-byte binary sniffing.

---

## Related Documentation

* Native English 5-minute quickstart: [`QUICKSTART_EN.md`](./QUICKSTART_EN.md)
* Native English four-stage closed-loop playbook: [`CLOSED_LOOP_PLAYBOOK_EN.md`](./CLOSED_LOOP_PLAYBOOK_EN.md)
* Native English specification & architecture overview: [`docs/spec/OVERVIEW_EN.md`](../spec/OVERVIEW_EN.md)
* Normative semantic lifter boundary specification: [`docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
* Analysis & interop CLI reference: [`docs/reference/cli/analysis_and_interop.md`](../reference/cli/analysis_and_interop.md)
