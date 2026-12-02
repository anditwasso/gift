> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/tutorials/02_your_first_verified_state_machine.md)

# Your First Verified State Machine

In this tutorial, you will build a panic-free escrow settlement state machine in Gift with value-conservation invariants and four-way `Outcome4` status codes. You will run the full verification loop (`giftc check`, `giftc check --llm-compact`, `giftc run`, `giftc verify`, and `gift-verifier`), deliberately inject a double-credit bug to see how contract checks catch illegal state transitions, fix it, and inspect the generated `#![no_std]` Rust-0 kernel.

## What You Will Build

An escrow machine with three accounts (`buyer`, `escrow`, `seller`) and three explicit phases:

| Phase | Meaning | Allowed Transitions |
| :--- | :--- | :--- |
| `0` (`Open`) | Funds reside with the buyer | `fund(amount)` -> `1` (`Funded`) |
| `1` (`Funded`) | Funds are locked in escrow | `release()` -> `2` (`Settled`), or `refund()` -> `0` (`Open`) |
| `2` (`Settled`) | Terminal state; funds belong to the seller | None (returns `Outcome4` `Fail`) |

Every transition returns an explicit `Outcome4` tag instead of panicking or throwing exceptions:

- `1` = `Ok` (transition succeeded)
- `2` = `Fail` (domain rejection: invalid phase or insufficient balance)
- `3` = `Cancel` (caller-initiated cooperative cancellation)
- `4` = `Halt` (unrecoverable boundary fault)

## Step 1: Model the State and `Outcome4`

Create `escrow_fsm.gift` using Gift's canonical **21-keyword** LL(1) syntax (no `@`, no `;`, no `/* */`):

```gift
//! Panic-free Escrow Settlement State Machine (Zone A + Outcome4 algebra).

/// Wire-tagged escrow state.
/// phase: 0 = Open, 1 = Funded, 2 = Settled.
type EscrowState {
  #1 phase: I64
  #2 buyer: I64
  #3 escrow: I64
  #4 seller: I64
  #5 total: I64
}

/// Four-way structured outcome: tag 1=Ok, 2=Fail, 3=Cancel, 4=Halt.
type Outcome4 {
  #1 tag: I64
  #2 payload: I64
}

/// Result of a state transition pairing the next state with an Outcome4 status.
type StepResult {
  #1 next_phase: I64
  #2 buyer: I64
  #3 escrow: I64
  #4 seller: I64
  #5 total: I64
  #6 outcome_tag: I64
}
```

Notice that `EscrowState` carries `total` explicitly alongside the three balances. That lets every transition state conservation as a local linear arithmetic relation over the record fields.

## Step 2: Implement Transitions with Conservation Invariants

Append the `fund` and `release` transitions to `escrow_fsm.gift`:

```gift
/// Locks `amount` from `buyer` into `escrow` when the machine is Open (phase 0).
fn fund(st: EscrowState, amount: I64) -> StepResult {
  always conserved_in: st.buyer + st.escrow + st.seller == st.total
  always non_negative_in: st.buyer >= 0 && st.escrow >= 0 && st.seller >= 0
  always positive_amount: amount > 0

  when st.phase == 0 && st.buyer >= amount {
    bind res = StepResult {
      next_phase: 1,
      buyer: st.buyer - amount,
      escrow: st.escrow + amount,
      seller: st.seller,
      total: st.total,
      outcome_tag: 1
    }
    never negative_buyer: res.buyer < 0
    keep conserved_out: res.buyer + res.escrow + res.seller == res.total
    res
  } else {
    bind rejected = StepResult {
      next_phase: st.phase,
      buyer: st.buyer,
      escrow: st.escrow,
      seller: st.seller,
      total: st.total,
      outcome_tag: 2
    }
    keep unchanged_conserved: rejected.buyer + rejected.escrow + rejected.seller == rejected.total
    rejected
  }
}

/// Releases all locked `escrow` funds to `seller` when Funded (phase 1).
fn release(st: EscrowState) -> StepResult {
  always conserved_in: st.buyer + st.escrow + st.seller == st.total
  always non_negative_in: st.buyer >= 0 && st.escrow >= 0 && st.seller >= 0

  when st.phase == 1 && st.escrow > 0 {
    bind res = StepResult {
      next_phase: 2,
      buyer: st.buyer,
      escrow: 0,
      seller: st.seller + st.escrow,
      total: st.total,
      outcome_tag: 1
    }
    never leftover_escrow: res.escrow != 0
    keep conserved_out: res.buyer + res.escrow + res.seller == res.total
    res
  } else {
    bind rejected = StepResult {
      next_phase: st.phase,
      buyer: st.buyer,
      escrow: st.escrow,
      seller: st.seller,
      total: st.total,
      outcome_tag: 2
    }
    keep unchanged_conserved: rejected.buyer + rejected.escrow + rejected.seller == rejected.total
    rejected
  }
}
```

Now add `main` to execute a full `Open -> Funded -> Settled` lifecycle plus an illegal post-settlement retry (which returns `outcome_tag == 2` without panicking):

```gift
/// Executes Open -> Funded -> Settled and verifies a rejected duplicate release.
fn main() -> I64 {
  bind s0 = EscrowState {
    phase: 0,
    buyer: 500,
    escrow: 0,
    seller: 100,
    total: 600
  }

  bind r1 = fund(s0, 300)
  bind s1 = EscrowState {
    phase: r1.next_phase,
    buyer: r1.buyer,
    escrow: r1.escrow,
    seller: r1.seller,
    total: r1.total
  }

  bind r2 = release(s1)
  bind s2 = EscrowState {
    phase: r2.next_phase,
    buyer: r2.buyer,
    escrow: r2.escrow,
    seller: r2.seller,
    total: r2.total
  }

  // Attempting to release again from phase 2 (Settled) returns Outcome4 Fail (tag 2).
  bind r3 = release(s2)
  print_i64(r2.seller)
  print_i64(r3.outcome_tag)
  r2.seller
}
```

### Key Patterns in This Machine

- **Branching with `when ... else`**: Gift uses `when` instead of `if`. Both branches must produce the same type (`StepResult`) and satisfy their local `keep` contracts.
- **No Panics on Invalid Transitions**: Calling `release` from `phase == 2` does not `unwrap()` or abort; it returns `outcome_tag: 2` (`Fail`) with balances preserved.
- **Zero Heap Allocation**: Every value is a fixed-size record passed by value semantics, requiring no garbage collector or heap allocator.

## Step 3: Check, Run, and Verify the Clean Machine

Run the static checker, compact diagnostic mode, deterministic VM, and Wall 2 certificate verification:

```sh
./target/debug/giftc check escrow_fsm.gift
./target/debug/giftc check --llm-compact escrow_fsm.gift
./target/debug/giftc run escrow_fsm.gift
```

Expected output:

```text
400
2
exit=400
steps=<deterministic step count>
```

Emit and independently verify the `GFC3-v1` certificate:

```sh
./target/debug/giftc verify escrow_fsm.gift --emit-gfc3 target/escrow_fsm.gfc3
./target/debug/gift-verifier \
  --verify-gfc3 target/escrow_fsm.gfc3 \
  --artifact escrow_fsm.gift
```

## Step 4: Deliberately Inject a Conservation Bug

Introduce a classic double-credit bug in `release`: credit `seller` with `st.escrow`, but omit zeroing out `escrow` (`escrow: st.escrow` instead of `escrow: 0`):

```diff
     bind res = StepResult {
       next_phase: 2,
       buyer: st.buyer,
-      escrow: 0,
+      escrow: st.escrow,
       seller: st.seller + st.escrow,
       total: st.total,
       outcome_tag: 1
     }
```

Re-run static checking and verification:

```sh
./target/debug/giftc verify escrow_fsm.gift
./target/debug/giftc check --llm-compact escrow_fsm.gift
```

Both `never leftover_escrow` and `keep conserved_out` are immediately violated by the transition:

```text
error[E-VER-CONTRACT-VIOLATION]: postcondition `conserved_out` is falsifiable
  --> escrow_fsm.gift:78:5
   |
71 |       escrow: st.escrow,
   |               --------- escrow balance retained after crediting seller
78 |     keep conserved_out: res.buyer + res.escrow + res.seller == res.total
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ invariant broken
   |
   = witness: st.phase = 1, st.buyer = 200, st.escrow = 300, st.seller = 100, st.total = 600
              => res.buyer + res.escrow + res.seller = 900 != 600
   = also violated: `never leftover_escrow` (res.escrow = 300 != 0)
```

No invalid `GFC3-v1` certificate is emitted, and you did not need to enumerate balance combinations manually to detect the double-credit.

> **Honest Boundary Check:** In `v0.2.0`, full automated SMT/Farkas lowering of arbitrary `always`/`never`/`keep` obligations into Wall 2 Gates 2–4 is tracked under `GAP-V3-01` in [`OPEN_GAPS.md`](../../OPEN_GAPS.md). Always pair inline contracts with `giftc run` and property tests until `GAP-V3-01` is closed.

## Step 5: Fix the Bug and Inspect the Panic-Free Rust-0 Kernel

Revert `escrow: st.escrow` back to `escrow: 0` and eject a standalone three-zone Rust 2024 workspace:

```sh
./target/debug/giftc eject escrow_fsm.gift -o target/ejected_escrow
```

Inspect `target/ejected_escrow/app_workflow/src/lib.rs`. Gift maps the domain core's `Result<T, DomainError>` onto a typed four-way `Outcome4<T>` enum:

```rust
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome4Tag {
    Ok = 0,
    TypedErr = 1,
    BoundedAbort = 2,
    HostPanic = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome4<T> {
    Ok(T),
    TypedErr(DomainError),
    BoundedAbort(u32),
    HostPanic(u32),
}
```

And `target/ejected_escrow/core_domain/src/lib.rs` begins with:

```rust
#![no_std]
#![forbid(unsafe_code)]
```

Every arithmetic operation in `core_domain` is either range-checked at compile time or lowered to checked arithmetic returning `DomainError::overflow()`, guaranteeing zero panics inside the state machine.

## Next Steps

- Drop `core_domain` directly into an existing production Rust service in [How-To: Embed Gift in an Existing Rust Cargo Project](../how-to/embed_gift_in_rust_cargo.md).
- Compare this escrow kernel with full production blueprints across finance (`D01`), cloud (`D02`), cryptography (`D03`), embedded (`D04`), and six more industries in the [Domain Architecture Atlas](../domains/README.md).
- Revisit the 60-second showcase flow (`01_payment_ledger.gift`, `02_fib_compute.gift` -> `42`, `05_multifile_stdlib_app.gift` -> `57`) in [60-Second Time-to-First-Proof Quickstart](QUICKSTART.md).
