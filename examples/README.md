# Gift Examples (`examples/`) — v0.2.0 Star-11

This directory contains positive-only **Gift Core v1.0** (`v0.2.0` Star-11) showcase programs. Negative test cases, diagnostic regressions, and compiler conformance fixtures live under `tests/` and are kept strictly separate from `examples/`.

## Directory Structure

```text
examples/
├── README.md
└── v1_showcase/
    ├── 01_payment_ledger.gift      # Zone A double-entry ledger with always/keep/never contracts
    ├── 02_fib_compute.gift         # Zone B deterministic compute & print_i64 output
    ├── 03_outcome4_async.gift      # Zone B Outcome4 status algebra & BufLease port workflow
    └── 04_ct_mac.gift              # Zone A constant-time 256-bit MAC tag verification
```

## Showcase Programs (`examples/v1_showcase/`)

| File | Zone | Focus | Expected `main()` Result |
|---|---|---|---|
| [`01_payment_ledger.gift`](v1_showcase/01_payment_ledger.gift) | Zone A | Wire-tagged `Ledger` record (`#1`–`#3`) with inline `always`, `keep`, and `never` conservation contracts | `400` |
| [`02_fib_compute.gift`](v1_showcase/02_fib_compute.gift) | Zone B | Pure helper composition, recursive `fib(8)`, and `print_i64` output | `42` |
| [`03_outcome4_async.gift`](v1_showcase/03_outcome4_async.gift) | Zone B | Four-way `Outcome4` status algebra (`1=Ok`, `2=Fail`, `3=Cancel`, `4=Halt`) and linear `BufLease` `AsyncChannelPort` workflow | `64` |
| [`04_ct_mac.gift`](v1_showcase/04_ct_mac.gift) | Zone A | Constant-time 256-bit `MacTag` verification via branchless XOR-OR accumulation with zero secret-dependent control flow | `1` |

## Running with the Star-11 Toolchain (`v0.2.0`)

The `v0.2.0` Star-11 release ships three binaries: `giftc`, `gift-verifier`, and `gift-ops`.

```bash
# Type-check and verify contracts
giftc check examples/v1_showcase/01_payment_ledger.gift

# Execute via the reference interpreter / runtime
giftc run examples/v1_showcase/02_fib_compute.gift

# Build verified artifacts
giftc build examples/v1_showcase/03_outcome4_async.gift
giftc build examples/v1_showcase/04_ct_mac.gift

# Inspect standalone TCB verifier and ops CLI
gift-verifier --help
gift-ops --help
```
