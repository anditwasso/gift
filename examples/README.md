> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/examples/README.md)

# Gift Examples (`examples/`)

Positive showcase programs and LangSec specification targets written against [Clean Spec v1.0](../spec/README.md). Negative regressions and adversarial fixtures belong in `tests/`, strictly separate from positive examples.

## 1. Directory Layout

```text
examples/
├── README.md
├── v1_showcase/
│   ├── 01_payment_ledger.gift         # Zone A wire-tagged Ledger record + conservation contracts
│   ├── 02_fib_compute.gift            # Zone B deterministic compute & print_i64 output
│   ├── 03_outcome4_async.gift         # Zone B Outcome4 algebra & linear BufLease port workflow
│   ├── 04_ct_mac.gift                 # Zone A branchless constant-time 256-bit MacTag check
│   ├── 05_multifile_stdlib_app.gift   # Zone A std.core.math & std.core.num linking + tree-shaking
│   ├── 06_crypto_ledger_e2e.gift      # Zone A end-to-end authenticated crypto vault ledger
│   └── 07_full_stack_runtime_app.gift # Zone A full-stack stdlib quota & settlement pipeline
└── langsec_http1_framer/
    ├── README.md                      # RFC 9110/9112 anti-smuggling invariants & 5 CVE negative specs
    ├── http1_framer_spec.gift         # Zone A zero-copy Sans-I/O HTTP/1.1 framer target
    └── vectors.json                   # Positive & adversarial HTTP/1.1 test vectors
```

## 2. Runnable Showcase Programs (`examples/v1_showcase/` — 7 Programs)

For step-by-step verification walkthroughs and deterministic VM outputs for the core showcase programs, see the [60-Second Quickstart](../docs/tutorials/QUICKSTART.md); domain mappings reference the [Domain Architecture Atlas (`D01`–`D10`)](../docs/domains/README.md):

- [`01_payment_ledger.gift`](v1_showcase/01_payment_ledger.gift) (**Zone A** · [`D01`](../docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) · expected `main()` = `400`): Wire-tagged `Ledger` record (`#1`–`#3`) with inline `always`/`keep`/`never` conservation invariants.
- [`02_fib_compute.gift`](v1_showcase/02_fib_compute.gift) (**Zone B** · [`D06`](../docs/domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) · expected `main()` = `42`): Helper composition, recursive `fib(8)`, and deterministic `print_i64` output.
- [`03_outcome4_async.gift`](v1_showcase/03_outcome4_async.gift) (**Zone B** · [`D02`](../docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md), [`D09`](../docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) · expected `main()` = `64`): 4-way 0-indexed `Outcome4` semilattice (`0=Ok < 1=Fail < 2=Cancel < 3=Halt`) and linear `BufLease` port workflow.
- [`04_ct_mac.gift`](v1_showcase/04_ct_mac.gift) (**Zone A** · [`D03`](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · expected `main()` = `1`): Constant-time 256-bit `MacTag` verification via XOR-OR accumulation (zero secret-dependent branches).
- [`05_multifile_stdlib_app.gift`](v1_showcase/05_multifile_stdlib_app.gift) (**Zone A** · [`D04`](../docs/domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md), [`D10`](../docs/domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) · expected `main()` = `57`): Multi-file standard library linking (`std.core.math`, `std.core.num`), reachability tree-shaking, and inline contracts.
- [`06_crypto_ledger_e2e.gift`](v1_showcase/06_crypto_ledger_e2e.gift) (**Zone A** · [`D01`](../docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md), [`D03`](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · expected `main()` = `998`): End-to-end authenticated `VaultLedger` combining wire-tagged records, exhaustive `match`, bounded `for` loops, conservation contracts, and constant-time `AuthTag` checks.
- [`07_full_stack_runtime_app.gift`](v1_showcase/07_full_stack_runtime_app.gift) (**Zone A** · [`D01`](../docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md), [`D02`](../docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md), [`D05`](../docs/domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) · expected `main()` = `215`): Full-stack quota and settlement pipeline combining `std.core.math` / `std.core.num` imports, wire-tagged structs, exhaustive `match`, bounded `for` loops, and inline contracts.

## 3. Flagship LangSec Specification Target (`examples/langsec_http1_framer/`)

| File | Zone | Domain Mapping | Status & Focus |
| :--- | :---: | :---: | :--- |
| [`langsec_http1_framer/http1_framer_spec.gift`](langsec_http1_framer/http1_framer_spec.gift) ([`README.md`](langsec_http1_framer/README.md), [`vectors.json`](langsec_http1_framer/vectors.json)) | Zone A | [`D03`](../docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md), [`D09`](../docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | Zero-copy, Sans-I/O RFC 9110 / RFC 9112 HTTP/1.1 request framing and anti-smuggling state machine with 5 CVE negative-variant mutation specs (`CVE-2022-32213`, `CVE-2023-30589`, `CVE-2022-32214`/`32215`, `CVE-2021-40346`, `CVE-2023-25725`). Full native lowering and arbitrary-contract Wall 2 VC emission are tracked in [`OPEN_GAPS.md`](../OPEN_GAPS.md). |

## 4. Verified CLI Workflows (`giftc check`, `giftc verify`, `giftc run`)

Run static checking, Wall 2 `GFC3-v1` certificate generation/verification, and deterministic `UpqVm` execution directly against any showcase program:

```sh
# 1. Static type, memory, effect, and contract checking
giftc check examples/v1_showcase/01_payment_ledger.gift
giftc check examples/v1_showcase/06_crypto_ledger_e2e.gift --llm-compact

# 2. Emit a GFC3-v1 proof certificate and validate with the isolated Wall 2 verifier
giftc verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/01_payment_ledger.gfc3
gift-verifier --verify-gfc3 target/01_payment_ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift

# 3. Execute deterministically inside UpqVm (deny-by-default CapabilityGate)
giftc run examples/v1_showcase/02_fib_compute.gift
giftc run examples/v1_showcase/05_multifile_stdlib_app.gift
giftc run examples/v1_showcase/06_crypto_ledger_e2e.gift
giftc run examples/v1_showcase/07_full_stack_runtime_app.gift

# 4. Build native/Wasm targets or inspect IR and causal quadruples
giftc build examples/v1_showcase/03_outcome4_async.gift --target elf64 -o target/03_outcome4.out
giftc build examples/v1_showcase/04_ct_mac.gift --target wasm -o target/04_ct_mac.wasm
giftc inspect examples/v1_showcase/01_payment_ledger.gift
```

## 5. Companion Tutorials and Domain Blueprints

- **Tutorials**: [5-Minute Quickstart](../docs/tutorials/01_five_minute_quickstart.md) · [Your First Verified State Machine](../docs/tutorials/02_your_first_verified_state_machine.md) · [Quickstart Reference](../docs/tutorials/QUICKSTART.md)
- **Domain Architecture Atlas (`D01`–`D10`)**: [`docs/domains/README.md`](../docs/domains/README.md) (see also [`D07`](../docs/domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) and [`D08`](../docs/domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) for simulation/DSP and clinical safety blueprints)
- **CLI & Trust Boundary**: [CLI Reference](../docs/reference/CLI_REFERENCE.md) · [Trust Boundary](../TRUST_BOUNDARY.md)
