# 03. Formal Theory, 3-Zone Architecture, MVS-2A & Lossless Lowering (M1–M22, M29)

## 1. Three-Zone Selective Control & Six-Layer Ownership Map
- **Zone A (`core_m0`)**: Pure, total, deterministic, `#![no_std]`, zero heap allocation, `#![forbid(unsafe_code)]`, SMT-verified (`GFC1 v2`) + Wall 2 audited.
- **Zone B (`dist_m2`)**: Durable distributed orchestration (`PersistedCps<S>`, `!CPS Db.Tx`, 3-Tier `E2.Outbox`, `EventInbox`, CALM lattices, Timed Affine MPST, Saga compensation), `#![forbid(unsafe_code)]`, zero `tokio`/`sqlx`/`hyper`/`reqwest`/`libc`.
- **Zone C (`app_host`)**: Panic-contained (`gift_host_firewall`: `catch_unwind` + `QuarantineGuard`), effect-pruned (`default = []`), wheel-first I/O adapters (`sqlx`, `axum`, `reqwest`, `aws-lc-rs`, `jiff`, `tantivy`, `rdkafka`, `open-feature`), mandatory `Untrusted<T>` ingress taint.
- **6 Layers (L0–L5)**: L0 Core Calculus/Grammar -> L1 MVS-2A/MemIR -> L2 Algebraic Effects & Stdlib -> L3 Verification/CPS/Distributed Lowering -> L4 Swappable Host Adapters -> L5 Tooling (`gift-lsp`, `gift-vm`, `gift ops`).

## 2. Core Formal Guarantees (M22 10-Track Proofs)
1. **Core Calculus & Remy Row Effects**: Principal typeability with acyclic effect bundles, ordered shadowing (`Db.Tx : Db + !CPS`), and monomorphic mutual-recursion SCCs.
2. **MVS-2A Borrow Preservation**: Invariants I1–I4 (Aliasing XOR Mutability, Ancestor/Descendant Freeze, 1-shot Linear Leases, Deterministic LIFO Drop) + lowering transforms (`T_a` ANF hoisting, `T_b` disjoint field splitting, `T_c` `CowArc` Zone B sharing, `T_d` `FnOnce`/`FnMut` closure capture, `T_e` SSA re-borrow ordering) formally guarantee `rustc` NLL acceptance with zero surface lifetimes and zero Polonius.
3. **Mode 3 IFC / TINI & `Decimal<S>`**: `Untrusted<T>` -> `Verified<T>` (transparent read-projection preserving interior tainted fields), `Secret<T>` (`!Display`, `!Codec`, `!ObsSafe`, zeroizing, `CtChoice` constant-time), `StaleView<T>` (outward projection + 1-bit `pc_stale` redline ban), exact `i128`/`I256` single-rounding `Decimal<S>`.
4. **Salsa 2022 Incremental Equivalence**: 4-hash interface early-cutoff firewall (`GFI1 v2`) guarantees body edits never invalidate downstream callers or LLM prompt-cache prefixes.
5. **100% Lossless Lowering Proof (`S_0 -> E_{1..28}`)**: Every Zero-`@` construct lowers deterministically onto the full M1–M28 stack with weak observational bisimulation across AOT `core_m0`, `gift-vm` (`GFVM1`), and Tier 2 DST (`SimRuntime`).
