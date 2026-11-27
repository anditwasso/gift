# Gift 0.1.0 — Four-Stage Closed-Loop Engineering Playbook (English)

> **Document Class**: Diataxis How-To Guide (Native English) | **Normative Spec**: [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) | **CLI Reference**: [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)

This playbook walks through Gift's four-stage closed-loop engineering workflow end to end:

```text
Stage 1 (spec-trace) -> Stage 2 (evidence-gate) -> Stage 3 (build) -> Stage 4 (feedback-ingest)
       ^                                                                        |
       +------------- constraint patch + regression test + rollback ------------+
```

Every `giftc --json` command emits the canonical `gift.cli.envelope.v1` JSON envelope and uses deterministic process exit codes:

| Exit Code | Constant | Meaning |
| :---: | :--- | :--- |
| `0` | `GiftExitCode::Ok` | Command succeeded and all verification or gate checks passed. |
| `1` | `GiftExitCode::Failure` | Domain, verification, evidence-gate, or event-validation failure. |
| `2` | `GiftExitCode::UsageOrIo` | CLI flag/argument error, unreadable file, 16 MiB cap exceeded, or unsafe output path/symlink. |

---

## Prerequisites

* A built `giftc` binary (or `cargo build --workspace --locked` on Rust 1.85+ / Edition 2024; see [`QUICKSTART_EN.md`](./QUICKSTART_EN.md)).
* A working directory for a Zone A unit (`vault.gift`) and closed-loop output artifacts.

---

## Stage 1 — Intent & Constraint Traceability (`giftc spec-trace`)

Declare requirements (`// @req(...)`), evidence targets (`// @evidence(...)`), and executable invariants (`always`, `keep`, `never`) directly in your `.gift` source file.

Save the following Zone A unit as `vault.gift`:

```gift
// @req(REQ-VAULT-01)
// @evidence(proven)
type LedgerVault {
    balance: Int
    daily_limit: Int
    always balance >= 0
    always daily_limit >= 0
    never balance < 0

    fn withdraw(amount: Int) -> Outcome<Int, Text> {
        when amount <= 0 {
            .Fail("non_positive_amount")
        } else {
            when amount <= balance {
                .Ok(balance - amount)
            } else {
                .Fail("insufficient_balance")
            }
        }
    }
}
```

Run `giftc spec-trace` to extract the deterministic `RequirementId -> Declaration -> Constraint -> DecideHole -> EvidenceLevel` matrix:

```bash
giftc spec-trace vault.gift --json
```

### Example JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "spec-trace",
  "data": {
    "source_name": "vault.gift",
    "declarations": [
      {
        "kind": "type",
        "name": "LedgerVault",
        "line": 3,
        "requirements": [
          "REQ-VAULT-01"
        ]
      },
      {
        "kind": "fn",
        "name": "withdraw",
        "line": 10,
        "requirements": [
          "REQ-VAULT-01"
        ]
      }
    ],
    "constraints": [
      {
        "kind": "always",
        "expression": "balance >= 0",
        "line": 6,
        "owner_decl": "LedgerVault",
        "requirements": [
          "REQ-VAULT-01"
        ]
      },
      {
        "kind": "always",
        "expression": "daily_limit >= 0",
        "line": 7,
        "owner_decl": "LedgerVault",
        "requirements": [
          "REQ-VAULT-01"
        ]
      },
      {
        "kind": "never",
        "expression": "balance < 0",
        "line": 8,
        "owner_decl": "LedgerVault",
        "requirements": [
          "REQ-VAULT-01"
        ]
      }
    ],
    "holes": [],
    "rows": [
      {
        "requirement_id": "REQ-VAULT-01",
        "decl_names": [
          "LedgerVault",
          "withdraw"
        ],
        "constraint_lines": [
          6,
          7,
          8
        ],
        "open_holes": [],
        "evidence_level": "proven",
        "covered": true
      }
    ],
    "coverage": {
      "total_requirements": 1,
      "covered_requirements": 1,
      "requirements_with_open_holes": 0,
      "total_decls": 2,
      "total_constraints": 3,
      "total_open_holes": 0,
      "constraint_coverage_bps": 10000
    },
    "achieved_evidence": "proven",
    "matrix_sha256": "ab4e9c80f8c294b2e5a50861d1610b22068ea41e2fa22f8ae78280908afd75e0"
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`spec-trace`)

* `0`: Matrix generated successfully (all keys canonically ordered via `BTreeMap`/`BTreeSet`; `constraint_coverage_bps` uses integer basis points `0..=10000`).
* `2`: Missing `<file.gift>`, unknown CLI option, file unreadable, non-UTF-8 input, or input larger than 16 MiB.

---

## Stage 2 — Deterministic Guarantee & Evidence Gate (`giftc evidence-gate`)

Gift enforces a strict totally ordered four-tier evidence lattice:

```text
draft (0) < guarded (1) < dst (2) < proven (3)
```

Default zone release thresholds:

| Execution Zone | Default Minimum Evidence | Minimum Requirement Coverage | Open `decide(...)` Holes |
| :--- | :---: | :---: | :--- |
| **Zone A (`zone_a`)** | `proven` | `10000` bps (100.00%) | Forbidden |
| **Zone B (`zone_b`)** | `dst` | `8000` bps (80.00%) | Forbidden |
| **Zone C (`zone_c`)** | `guarded` | `5000` bps (50.00%) | Forbidden |

Run type/lowering verification and the release evidence gate:

```bash
giftc check vault.gift --json
giftc evidence-gate vault.gift --zone-a-min proven --json
```

### Real JSON Output — Passing Gate (Exit Code `0`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "evidence-gate",
  "data": {
    "source_name": "vault.gift",
    "zone": "zone_a",
    "decision": "allow",
    "passed": true,
    "achieved_evidence": "proven",
    "required_evidence": "proven",
    "open_hole_count": 0,
    "incident_hole_count": 0,
    "coverage_bps": 10000,
    "violations": [],
    "rollback_advice": {
      "should_rollback": false,
      "reason": "all zone evidence and zero-hole checks passed",
      "target_action": "proceed_with_release"
    }
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`evidence-gate`)

* `0`: Gate passed (`decision: "allow"`, `passed: true`).
* `1`: Gate failed (`decision: "block"` or `"rollback_recommended"`, `passed: false`). Violations are emitted both in `data.violations` and in top-level `diagnostics` using canonical codes: `E-GATE-OPEN-DECIDE-HOLE`, `E-GATE-INCIDENT-HOLE-OPEN`, `E-GATE-EVIDENCE-INSUFFICIENT`, `E-GATE-COVERAGE-LOW`, `E-GATE-MISSING-REQ`.
* `2`: Invalid CLI flag, invalid `--zone-a-min` value (must be `draft`, `guarded`, `dst`, or `proven`), or I/O error.

---

## Stage 3 — Proof-Erased Rust-0 Build (`giftc build`)

Once Stage 2 passes with exit code `0`, lower the verified `.gift` unit into a `#![forbid(unsafe_code)]`, zero-allocation Rust-0 crate:

```bash
giftc build vault.gift --out ./build/vault_crate
```

Optional release-grade verification before rollout:

```bash
# Verify a GFC1 v2 proof certificate with the independent Wall 2 kernel
giftc verify ./build/vault_crate/proof.gfc1.json

# Emit a reproducible build attestation for the output directory
giftc repro ./build/vault_crate --epoch 1764200000
```

### Expected Exit Codes (`build`)

* `0`: Rust-0 crate emitted cleanly to `--out <dir>`.
* `1`: Parse, type, effect, MVS-2A ownership, or lowering failure.
* `2`: Missing `<file.gift>`, invalid CLI options, or output directory I/O error.

---

## Stage 4 — Runtime Feedback Ingestion (`giftc feedback-ingest`)

When production telemetry, deterministic replay (`GFTREC01`), or shadow verification detects an anomaly, never apply an open-loop hotfix directly to generated code. Instead, capture the signal as a structured `FeedbackEvent` JSON file and ingest it back into Stage 1.

Supported `kind` values and their diagnostic codes and baseline escalated evidence levels:

| `kind` | Diagnostic Code | Baseline Required Evidence |
| :--- | :--- | :---: |
| `incident_replay` | `E-LOOP-INCIDENT-REPLAY` | `dst` |
| `shadow_divergence` | `E-LOOP-SHADOW-DIVERGENCE` | `dst` |
| `contract_drift` | `E-LOOP-CONTRACT-DRIFT` | `dst` |
| `slo_breach` | `E-LOOP-SLO-BREACH` | `guarded` |
| `rollback_trigger` | `E-LOOP-ROLLBACK-TRIGGER` | `proven` |

> **Evidence Escalation Rule**: If `current_evidence` is already at or above the baseline, ingestion escalates the required evidence level by one tier (saturating at `proven`).

### Real Input Payload (`incident_2026_0042.json`)

```json
{
  "event_id": "2026-0042",
  "kind": "incident_replay",
  "target_unit": "LedgerVault",
  "target_symbol": "withdraw",
  "trigger_field": "amount",
  "observed_value": "500001",
  "expected_predicate": "amount <= daily_limit",
  "current_evidence": "dst",
  "requirement_id": "REQ-VAULT-01",
  "trace_seed": 42019,
  "summary": "Withdrawal exceeded daily_limit during replay seed 42019"
}
```

Ingest the event and materialize the regression test and constraint patch files:

```bash
giftc feedback-ingest incident_2026_0042.json --out-dir ./feedback_out --json
```

### Example JSON Output (`gift.cli.envelope.v1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "feedback-ingest",
  "data": {
    "event_id": "2026-0042",
    "kind": "incident_replay",
    "diagnostic_code": "E-LOOP-INCIDENT-REPLAY",
    "regression_test_gift": "// @req(REQ-VAULT-01)\n// @evidence(proven)\n// replay_seed: 42019\n// summary: Withdrawal exceeded daily_limit during replay seed 42019\ntype Repro_2026_0042 {\n    always amount <= daily_limit\n    never amount == 500001\n    fn repro_withdraw() {\n        bind amount = 500001 //~ ERROR E-LOOP-INCIDENT-REPLAY\n        decide(\"INCIDENT-2026-0042: approve constraint patch for LedgerVault::withdraw\")\n    }\n}\n",
    "constraint_patch_gift": "always amount <= daily_limit\nnever amount == 500001",
    "approval_hole": "decide(\"INCIDENT-2026-0042: approve constraint patch for LedgerVault::withdraw\")",
    "required_evidence_level": "proven",
    "sha256_fingerprint": "8bcc529657f9ea9cb601bf55984368caf24472404374608578abf0180e5a022a",
    "written_files": [
      "./feedback_out/2026-0042_regression.gift",
      "./feedback_out/2026-0042_constraint.patch.gift"
    ]
  },
  "diagnostics": []
}
```

### Expected Exit Codes (`feedback-ingest`)

* `0`: Event validated, deterministic SHA-256 fingerprint computed, and (when `--out-dir` is set) `<stem>_regression.gift` and `<stem>_constraint.patch.gift` written safely.
* `1`: Malformed JSON or invalid event fields (`E-LOOP-INVALID-EVENT`).
* `2`: Missing `<event.json>`, bad CLI flags, input > 16 MiB, or unsafe `--out-dir` containing `..` path traversal or symlinks (`E-IO-PATH`, `E-IO-SYMLINK`).

---

## Rollback & Stop-Loss Protocol

As soon as `feedback-ingest` emits an incident regression file containing `decide("INCIDENT-...")`, running Stage 2 `evidence-gate` on the patched or regression `.gift` file automatically trips the rollback stop-loss circuit:

```bash
giftc evidence-gate ./feedback_out/2026-0042_regression.gift --zone-a-min proven --json
```

### Real JSON Output — Rollback Recommended (Exit Code `1`)

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": false,
  "command": "evidence-gate",
  "data": {
    "source_name": "./feedback_out/2026-0042_regression.gift",
    "zone": "zone_a",
    "decision": "rollback_recommended",
    "passed": false,
    "achieved_evidence": "draft",
    "required_evidence": "proven",
    "open_hole_count": 1,
    "incident_hole_count": 1,
    "coverage_bps": 0,
    "violations": [
      {
        "code": "E-GATE-OPEN-DECIDE-HOLE",
        "message": "1 unresolved `decide(...)` hole(s) block release in zone_a"
      },
      {
        "code": "E-GATE-INCIDENT-HOLE-OPEN",
        "message": "1 unresolved `decide(\"INCIDENT-...\")` approval hole(s) remain open"
      },
      {
        "code": "E-GATE-EVIDENCE-INSUFFICIENT",
        "message": "achieved evidence `draft` is below zone_a minimum `proven`"
      },
      {
        "code": "E-GATE-COVERAGE-LOW",
        "message": "requirement constraint coverage 0 bps is below zone_a threshold 10000 bps"
      }
    ],
    "rollback_advice": {
      "should_rollback": true,
      "reason": "open incident approval hole(s) (1) detected in zone_a",
      "target_action": "rollback_to_last_proven_verified_release"
    }
  },
  "diagnostics": [
    {
      "code": "E-GATE-OPEN-DECIDE-HOLE",
      "severity": "error",
      "message": "1 unresolved `decide(...)` hole(s) block release in zone_a"
    },
    {
      "code": "E-GATE-INCIDENT-HOLE-OPEN",
      "severity": "error",
      "message": "1 unresolved `decide(\"INCIDENT-...\")` approval hole(s) remain open"
    },
    {
      "code": "E-GATE-EVIDENCE-INSUFFICIENT",
      "severity": "error",
      "message": "achieved evidence `draft` is below zone_a minimum `proven`"
    },
    {
      "code": "E-GATE-COVERAGE-LOW",
      "severity": "error",
      "message": "requirement constraint coverage 0 bps is below zone_a threshold 10000 bps"
    }
  ]
}
```

### When `rollback_recommended` Triggers

`evaluate_evidence_gate` escalates from `block` to `rollback_recommended` (`should_rollback: true`, exit code `1`) whenever any of these three conditions holds:

1. At least one open `decide("INCIDENT-...")` approval hole is present (`incident_hole_count > 0`).
2. A Zone A module has any evidence gap (`achieved_evidence < required_evidence`, gap `>= 1`).
3. Any zone has a severe evidence gap of two or more tiers (`required.rank() - achieved.rank() >= 2`).

### Stop-Loss Recovery Steps

1. **Halt forward rollout** immediately when CI receives exit code `1` with `decision: "rollback_recommended"`.
2. **Execute `rollback_advice.target_action`**: revert traffic to the last release artifact whose manifest satisfied `required_evidence` (`rollback_to_last_proven_verified_release` for Zone A).
3. **Apply the constraint patch to Stage 1**: merge `always amount <= daily_limit` and `never amount == 500001` into `vault.gift`, tighten `withdraw` to enforce `amount <= daily_limit`, and archive the regression test.
4. **Close the human approval hole**: remove `decide("INCIDENT-2026-0042: ...")` only after engineering review signs off on the invariant change.
5. **Re-run Stage 1 -> Stage 2 -> Stage 3**: verify `spec-trace` returns `10000` bps coverage, `evidence-gate` returns `decision: "allow"` (exit `0`), and `build` emits the updated Rust-0 crate before re-deploying.

---

## Related Documentation

* Native English 5-minute quickstart: [`QUICKSTART_EN.md`](./QUICKSTART_EN.md)
* Native English external repository migration guide: [`MIGRATION_EN.md`](./MIGRATION_EN.md)
* Native English specification & architecture overview: [`docs/spec/OVERVIEW_EN.md`](../spec/OVERVIEW_EN.md)
* Normative four-stage closed-loop specification: [`docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
* Complete `giftc` CLI reference: [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
