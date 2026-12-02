> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/guides/POLYGLOT_MIGRATION.md)

# Polyglot Migration & Incremental Interop Guide (`v0.2.0`)

> **Distilled Active Guide** — Consolidates semantic/architectural equivalence across external ecosystems (`ROSETTA_STONE_MIGRATION_GUIDE`), Strangler Fig adoption (`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK`), and honest semantic-lifting limits (`SEMANTIC_LIFTER_BOUNDARY_SPEC`). For the 21-word lexical syntax & rejected tokens table, see [`AUTHORING_IDIOMATIC_GIFT.md`](AUTHORING_IDIOMATIC_GIFT.md).

## 1. Semantic & Architectural Equivalence (`Rust` / `Go` / `TS` / `Python` -> Gift)

| Architectural Concern | Rust | Go | TypeScript / Python | Gift Clean Spec v1.0 Architecture |
| :--- | :--- | :--- | :--- | :--- |
| **Ownership & Mutability** | Borrow lifetimes `'a`, `let mut`, explicit `.clone()` | Garbage-collected refs, aliasing pointers | Mutable GC objects | `'a`-free Mutable Value Semantics (**MVS-2A**); compiler infers borrows/last-use moves (`bind` immutable; explicit `<-` transitions). |
| **Error & External Failure Recovery** | `Result<T, E>`, `?`, `panic!` | `(T, error)`, `if err != nil` | Exceptions (`throw`, `try`/`catch`) | Domain `Result<T, E>`, `?` / `check`, plus structured external `Outcome4` (`Ok`, `Fail`, `Cancel`, `Halt`) separating retryable from ambiguous faults. |
| **Host Effects & Capabilities** | Traits / `dyn Port` / ambient std calls | Implicit interfaces / ambient std calls | `interface` / `Protocol` / ambient runtime | Explicit `port` boundary declarations + deny-by-default CLI `CapabilityGate` (`--allow-{net,fs,clock,env,ai}`). |
| **Dimensional Units & Determinism** | Manual newtypes | Wrappers / IEEE `float64` | Dynamic `number` / `Decimal` | Nominal `unit` dimensions and checked arithmetic. The [Rust-0 evidence contract](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) describes the range analysis and emission boundary. |
| **Schema Evolution & Bindings** | Serde attributes / protobuf files | Struct tags / protobuf | Runtime JSON / `.pyi` drift | Declare wire tags at the contract boundary per the [wire spec](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md). Generate host declarations with `bindgen`. `giftc pkg lock` records a manifest hash. |

## 2. Incremental Strangler Fig Migration Workflow

Never rewrite a working legacy repository in one pass. Extract one pure domain slice (billing invariant, state machine, parser kernel, or constant-time verifier) and migrate incrementally:

1. **Specify the Boundary Slice**: Model the slice as a Zone A/B `.gift` module with `#N`-compatible `type` records and explicit `port` boundaries (`examples/v1_showcase/01_payment_ledger.gift`, `03_outcome4_async.gift`).
2. **Generate and verify the boundary declarations.**
   - Emit host bindings via `giftc bindgen --lang <rust|ts|python|wit> <slice.gift> -o <out>`.
   - Use the current [wire and binding entry point](../../contracts/README.md). Define HTTP and RPC schemas at the application boundary and test their real consumers.
   - Optionally eject a Rust 2024 crate workspace (`giftc eject <slice.gift> -o <dir>`) so Rust consumers can integrate its domain crate.
3. **Verify the seam and the migrated behavior.**
   - Use `giftc compat-check <baseline.gift> <candidate.gift>` for public function presence, parameter count, and return types. Verify wire tags, encoded payloads, and legacy schema compatibility with seam-specific fixtures.
   - Run both systems on the same pinned inputs and compare their observable results. Use `giftc build <slice.gift> --verify-diff` for the separate check of pre/post-optimization `UpqVm` behavior.

### Shadow comparison and cutover

For untrusted source, start from a pinned read-only checkout or archive. Bound the entry count, expanded size and scan (reference intake caps: directory depth `<= 32`, `<= 4 MiB` per file, `<= 256 MiB` total, `<= 50,000` files). Reject paths that escape the root and entries with link or reparse behavior that can change what is read. Source intake does not execute project scripts. Use a separately approved execution environment for a legacy oracle.

Define a nonempty case set with stable case IDs and ordered steps. Pin source revisions, replay input, seeds, clocks, external replies and fault schedules. Compare values, externally visible effects and recovery behavior at their boundaries. Record expected static rejection separately from a legacy runtime failure or an intentional semantic difference. Use exact output fixtures for compatibility and report coverage, open holes, and complexity under separate measures.

Before cutover, verify real consumers at the wire seam, including existing and newer schemas, expected rejection and replay after failure. Keep a reversible canary and a documented rollback condition. Track each unresolved semantic decision with an ID, an owning boundary and the evidence that will discharge it. The old `compare-repo`, `LIFT-HOLE` marker and `gift-lift.lock.json` reporting contract are retrievable in the [retirement inventory](../archive/README.md#retired-file-inventory).

## 3. Semantic boundaries and evidence

By Rice's theorem and the Spec–Intent Gap ([`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)), **fully lossless automatic decompilation of arbitrary legacy repos into Zone A proofs is impossible**:

| Decision | Information to preserve | Evidence |
| --- | --- | --- |
| Lift pure domain logic | Value semantics, numeric behavior and authored invariants | Compare behavior on boundary inputs and discharge any stated proof obligation. |
| Translate only a structural slice | Source shape, stable identities and explicit unresolved assumptions | Trace the translated form and record typed holes with their evidence limits. |
| Keep a host seam | Reflection, dynamic dispatch, external resources, foreign pointers and ABI contracts | Declare capabilities at a `port` and test cleanup, timeouts, malformed values and typed failure across the seam. |

Differential comparison is an evidence method applicable to each decision above. During intake, account for macros and build-time expansion, dynamic dispatch and reflection, exceptional cleanup, floating-point edge cases, native ABI and undefined-behavior assumptions. Retain a stable unresolved identity and its evidence inputs, including the source symbol, revision, span and reason. A source digest identifies the evidence snapshot.

On resynchronization, compare the last accepted upstream, new upstream and current local translation per affected symbol. An upstream-only change needs a fresh translation and evidence. A local-only change remains visible with its scope. Concurrent changes require explicit resolution and invalidate the old equivalence finding for the affected symbol. An unresolved decision, finite shadow comparison and proved pure relation carry different evidence. Reject a cutover that depends on behavior whose required evidence is unsettled.

The historical lifter design used Tier 0 for exact pure lifting with proof, Tier 1 for approximate translation with typed holes, Tier 2 for finite shadow parity, and Tier 3 for permanent opacity at a Zone C seam. These labels describe the original design. The [retirement inventory](../archive/README.md#retired-file-inventory) identifies its exact source.

### Zero-Silent-Drop Per-Language Hazards & Clean Spec Migration Redlines

Never silently drop, weaken, or heuristically guess invariants for unprovable or unsafe source semantics. Either isolate them permanently behind a Zone C `port` seam or emit an explicit `decide("reason")` typed hole (`E-ZONE-BOUNDARY`, `E-SYN-NO-UNSAFE`):

| Source Ecosystem | High-Risk Constructs (Never Silently Drop) | Mandatory Gift Disposition |
| :--- | :--- | :--- |
| **Rust source** | Unexpanded `macro_rules!` / proc-macros, HRTB `for<'a>`, `unsafe`, raw pointers, `Pin`, `UnsafeCell`, `extern "C"` | Isolate `unsafe`/`extern "C"`/FFI behind Zone C `port`; emit `decide("...")` for unexpanded or non-decidable pure logic. |
| **Go source** | `reflect`, `any` / dynamic type assertions, `defer`/`panic`/`recover`, implicit `init()` ordering, `goroutine`+`cgo` | Route concurrent coordination to Zone B `port` + `Outcome4`; isolate `unsafe.Pointer`/`cgo` to Zone C; flag reflection/nonlocal panic with `decide("...")`. |
| **TypeScript source** | `any`, unchecked `as unknown as T` casts, IEEE-754 `NaN`/`-0`, `eval`, `Proxy`/`Reflect`, N-API addons | Convert exact decimals to `Decimal<S>`; isolate `eval`/host addons to Zone C `port`; emit `decide("...")` on untyped branches. |
| **Python source** | Dynamic dispatch without types, mutable defaults, exceptions for control flow, `*args`/`**kwargs`, `ctypes`/`cffi` | Isolate FFI/metaclass/dynamic imports to Zone C; convert control-flow errors to explicit `Outcome4` / `check ... else`. |
| **C / C++ source** | Preprocessor token pasting, template metaprogramming, pointer arithmetic, strict-aliasing / signed UB, `setjmp`/`longjmp`, bitfield ABI | Isolate raw memory, pointer arithmetic, and C ABI seams behind Zone C `port`; explicitly bound integer arithmetic in Zone A/B. |

Apply four hard Clean Spec v1.0 rewrites during migration (see [`AUTHORING_IDIOMATIC_GIFT.md`](AUTHORING_IDIOMATIC_GIFT.md)):

1. **No binary floats in Zone A/B**: convert `0.1`-style decimal assumptions to `Decimal<S>` with explicit rounding (or confine IEEE-754 `TotalF64` to Zone C).
2. **No chained comparisons**: expand `0 <= x < n` to `0 <= x && x < n`.
3. **No unbounded loops in Zone A**: rewrite `while cond` loops to bounded `for ... in ...` iteration or move unbounded event loops to Zone B/C host boundaries.
4. **Canonical duration units**: normalize durations to `ns`, `us`, `ms`, `s`, `min`, `h` (never `m` for minutes, avoiding collision with SI meters).

> **v0.2.0 CLI Scope Note**: Current `v0.2.0` (`bin/giftc/src/main.rs`) executes incremental migration through `giftc bindgen`, `giftc eject`, `giftc compat-check`, `giftc check`, and `giftc build --verify-diff` rather than automated whole-repo `lift-repo` drivers ([`OPEN_GAPS.md`](../../OPEN_GAPS.md)).
