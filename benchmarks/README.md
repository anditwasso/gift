> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/benchmarks/README.md)

# Gift 4D Falsifiable Benchmark Suite (`benchmarks/`)

This directory provides a non-toy, four-dimensional falsifiable evaluation harness and Tier-2 paired statistical significance suite for Gift programs and verification pipelines. Normative protocol rules, hardware pinning, and release gates (`G1`–`G3`) live in [`docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md`](../docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md); industry domain mappings (`D01`–`D10`) live in [`docs/domains/README.md`](../docs/domains/README.md).

## Four Evaluation Dimensions

1. **`D1_compile_and_verify_pass_at_1`**: First-attempt compilation and formal contract verification rate under Wall 2.
2. **`D2_mutation_kill_rate`**: Fraction of single-line injected security bugs (such as HTTP/1.1 smuggling mutations, path-traversal bypasses, or overflow-guard removals) rejected at compile/verify time.
3. **`D3_adversarial_vector_rejection`**: Fraction of adversarial wire or runtime inputs rejected fail-closed with structured errors.
4. **`D4_determinism_and_zero_panic`**: Zero panics, zero heap allocations in Zone A targets, and deterministic output across seeds.

## Task Inventory (`tasks_manifest.json`)

| Task ID | Domain Blueprint (`docs/domains/`) | Standard / Reference | Min Positive / Adversarial / Mutations |
| :--- | :--- | :--- | :---: |
| `T01_http1_langsec_framer` | [`D03` Cryptography & LangSec](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | RFC 9110 / RFC 9112 ([`http1_framer_spec.gift`](../examples/langsec_http1_framer/http1_framer_spec.gift)) | 10 / 12 / 5 |
| `T02_tar_path_traversal_guard` | [`D03` Cryptography & LangSec](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | IEEE Std 1003.1-2001 (ustar/PAX) | 8 / 10 / 4 |
| `T03_policy_rbac_eval` | [`D02` Cloud Backend & AuthZ](../docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | NIST RBAC / Deny-Overrides | 8 / 8 / 4 |
| `T04_double_entry_conservation` | [`D01` Finance & Clearing](../docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | [`06_crypto_ledger_e2e.gift`](../examples/v1_showcase/06_crypto_ledger_e2e.gift) | 8 / 8 / 4 |
| `T05_ct_mac_constant_time` | [`D03` Cryptography & LangSec](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) | [`04_ct_mac.gift`](../examples/v1_showcase/04_ct_mac.gift) | 6 / 6 / 3 |
| `T06_gfc3_varint_wire_decoder` | [`D09` Networking & Storage](../docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | [`gfc3.rs`](../crates/gift-tcb-core/src/gfc3.rs) | 8 / 10 / 4 |

## Anti-Cheating Gate & Tier-2 McNemar Significance

Both [`run_4d_falsifiable_eval.py`](run_4d_falsifiable_eval.py) and [`mcnemar_significance.py`](mcnemar_significance.py) enforce the fail-closed Anti-Cheating Gate specified in [`FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md`](../docs/benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md) before computing paired statistics:

- Rejects mismatched `(task_id, seed)` alignment or duplicate pair keys.
- Rejects `unsafe`, `sorry`/`admit`, `.unwrap()`/`.expect()`/`panic!`, and tautological contracts (`always ...: true`, `keep ...: true`, `never ...: false`).
- Rejects hardcoded lookup-table memorization or missing negative witnesses.
- Computes exact two-sided McNemar p-values via log-space binomial summation (`exact_binomial_two_sided_p`) alongside continuity-corrected chi-square and paired delta rate.

## Usage

```sh
python3 benchmarks/mcnemar_significance.py --self-test
python3 benchmarks/run_4d_falsifiable_eval.py --audit-only
```
