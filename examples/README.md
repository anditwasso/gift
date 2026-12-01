# Gift Examples (`examples/`) — `v0.2.0` Star-11

Positive showcase programs written against [Clean Spec v1.0](../spec/README.md). Negative regressions and adversarial fixtures belong in `tests/`, strictly separate from positive examples.

## Directory Layout

```text
examples/
├── README.md
└── v1_showcase/
    ├── 01_payment_ledger.gift      # Zone A wire-tagged Ledger record + conservation contracts
    ├── 02_fib_compute.gift         # Zone B deterministic compute & print_i64 output
    ├── 03_outcome4_async.gift      # Zone B Outcome4 algebra & linear BufLease AsyncChannelPort
    └── 04_ct_mac.gift              # Zone A branchless constant-time 256-bit MacTag check
```

## Showcase Programs (`examples/v1_showcase/`)

| File | Zone | Focus | Expected `main()` Result |
| --- | :---: | --- | :---: |
| [`01_payment_ledger.gift`](v1_showcase/01_payment_ledger.gift) | Zone A | Wire-tagged `Ledger` record (`#1`–`#3`) with inline `always`/`keep`/`never` conservation invariants | `400` |
| [`02_fib_compute.gift`](v1_showcase/02_fib_compute.gift) | Zone B | Helper composition, recursive `fib(8)`, and `print_i64` output | `42` |
| [`03_outcome4_async.gift`](v1_showcase/03_outcome4_async.gift) | Zone B | 4-way `Outcome4` status algebra (`1=Ok`, `2=Fail`, `3=Cancel`, `4=Halt`) and linear `BufLease` port workflow | `64` |
| [`04_ct_mac.gift`](v1_showcase/04_ct_mac.gift) | Zone A | Constant-time 256-bit `MacTag` verification via XOR-OR accumulation (zero secret-dependent control flow) | `1` |

## Try the Showcase

```sh
giftc check examples/v1_showcase/01_payment_ledger.gift
giftc run examples/v1_showcase/02_fib_compute.gift
giftc build examples/v1_showcase/03_outcome4_async.gift
giftc build examples/v1_showcase/04_ct_mac.gift
```

See the [Quickstart Tutorial](../docs/tutorials/QUICKSTART.md) and [CLI Reference](../docs/reference/CLI_REFERENCE.md) for target selection and certificate inspection.
