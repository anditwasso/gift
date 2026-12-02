> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)

# Gift Zero-Overhead Rust-0 Code Generation & Three-Zone Ejection Standard (Rust-0 Codegen Standard)

> **Normative Plane 3 Architecture Specification** (`GIFT-ARCH-RUST0-CODEGEN-STD-2026` · `v0.2.0` 27-Crate Workspace · ISO 42010 / RFC 2119) — Specifies `crates/gift-codegen/src/rust0_masterpiece.rs` 9-pass Rust-0 lowering, `'a`-free borrow elimination, the **`R01`–`R16` + `ZA01`–`ZC02` `10,000 bps` audit contract**, and Three-Zone acyclic workspace ejection (`giftc eject`). Paired with [Clean Spec §05](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md), [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md), [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md), [`docs/domains/README.md`](../domains/README.md), [`Gift65`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean), and [`range_cert.rs`](../../crates/gift-verify/src/range_cert.rs).

## 1. Design Principles & Four Non-Negotiable Redlines

Gift Clean Spec v1.0 (21-word surface syntax covering [all 10 industry domains `D01`–`D10`](../domains/README.md) with `+0` global keywords) flows through `gift-syntax` -> `gift-ir` (128-bit `UpqModule` + optimization pipeline) -> `gift-typeck` / `gift-mem` / `gift-effect` / `gift-verify`, and is emitted via `emit_single_crate_rust0` (`--target rust0`) or `emit_masterpiece_rust0` (`giftc eject`) as human-readable Rust 2024 source compilable directly by native `rustc`:

1. **Zero Compromise on the Safe Subset**: Every generated module and workspace root **MUST** declare `#![forbid(unsafe_code)]`, forbidding `unsafe`, raw-pointer casts, and `core::mem::transmute`.
2. **Zero Warnings & Zero Suppression Attributes**: Generated Rust 2024 code **MUST NOT** insert `#[allow(...)]` or `#![allow(...)]` warning exemptions and MUST compile cleanly under `rustc --edition 2024 -C opt-level=3 -D warnings`.
3. **Byte-Exact Determinism**: The code generator and auditor **MUST NOT** use `HashMap`/`HashSet`/`RandomState` or wall-clock time; all symbol maps and emitted file trees are ordered lexicographically via `BTreeMap` / `BTreeSet`.
4. **Fail-Closed Arithmetic Erasure**: Overflow checks may be omitted ONLY when a `VerifiedRange` from [`crates/gift-verify/src/range_cert.rs`](../../crates/gift-verify/src/range_cert.rs) statically proves non-overflow via lossless `i128` interval arithmetic; under-constrained operations **MUST** fall back to safe checked arithmetic.

## 2. 9-Pass Rust-0 Code Generation & `'a`-Free Borrow Elimination

### 2.1 9-Pass Emission & Audit Pipeline (`rust0_masterpiece.rs` + Upstream `gift-ir` / `gift-verify`)

The diagram below shows the responsibility decomposition of the emitter design. For live call sites, audit coverage, and independent verification scope, see [Current Entrypoints & Evidence](#rust0-evidence-boundary).

```text
[UpqModule + optimizer + compiler-derived range records]
        |
        +--> Pass 1: Borrow Elision & Ownership Moves (MVS-2A -> &T / &str / &[T] / Copy / move)
        +--> Pass 2: Range-based arithmetic emission (i128 range -> checked or wrapping operation)
        +--> Pass 3: Zero-Intermediate-Vec Iterator & Pipeline Fusion
        +--> Pass 4: Exhaustive Pattern, #[repr(u8)] & NonZero* Niche Lowering
        +--> Pass 5: Zero-Heap Zone A Types, Descending-Alignment Zero-Pad Structs & #[repr(transparent)] unit
        +--> Pass 6: Gated const fn Promotion (private pure fns or explicitly const public contracts; HIR-08 safe)
        +--> Pass 7: #![no_std] Compact Error Enums + #[cold] Rejection Paths (preserving HIR-07 failure visibility)
        +--> Pass 8: audit_rust0_masterpiece / audit_rust0_for_zone (16 Base + 7 Zone Rules, 10,000 bps Gate)
        +--> Pass 9: Deterministic 3-Zone Workspace Emission (core_domain / app_workflow / host_runtime + Cargo.toml)
```

### 2.2 Automatic Elimination of Five Low-Level Borrow Traps & Zero-`'a` Philosophy

Gift does not expose `'a` lifetime parameters at the surface level (delegating ownership to MVS-2a value/affine semantics) while eliminating five classic borrow-checker traps during structured Rust emission:
- **Multi-Input Return Disambiguation**: Helper patterns that would return local borrows converge to value semantics, slice views, or static handles, guaranteeing zero `'a` leakage across core domain and persistence boundaries;
- **ANF Evaluation-Order Hoisting**: Eliminates simultaneous read/write borrow overlap on the same path by evaluating read-only subexpressions before entering a mutable receiver;
- **Disjoint Field Projection**: Statically disjoint fields use explicit pattern destructuring instead of whole-struct exclusive mutable borrows;
- **Zero Self-Referential Structs**: Uses index handles or relative offset views instead of self-referential pointers within an aggregate root, keeping structs freely movable (`Unpin`);
- **`PersistedCps` `'static` Boundary**: State frames spanning suspension points strictly hold owned fields so frames can be deterministically persisted and restored.

### 2.3 `giftc eject` Three-Zone Acyclic Workspace Topology & Intent Redlines

Running `giftc eject <file.gift> [-o <dir>]` (with optional Tier 3 Zone C wheel injection) emits a Three-Zone Cargo workspace. Its dependency architecture is described below; see [Current Entrypoints & Evidence](#rust0-evidence-boundary) for current check boundaries:
- **`core_domain/` (Zone A)**: `#![no_std]` + `#![forbid(unsafe_code)]`, zero external dependencies, housing pure domain types, invariants, and arithmetic kernels;
- **`app_workflow/` (Zone B)**: Depends unidirectionally on `core_domain`, housing `Outcome4` state orchestration and managed workflows;
- **`host_runtime/` (Zone C)**: Depends unidirectionally on `app_workflow` / `core_domain`, attaching to the 6-layer runtime isolation boundary ([`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)) and isolating host I/O, FFI, and effect-pruned Tier 3 dependencies (when Zone C wheel injection is enabled, [`crates/gift-codegen/src/sota_wheels_synth.rs`](../../crates/gift-codegen/src/sota_wheels_synth.rs) writes only triggered crates from the [21/21 Zone C Wheel Matrix](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) into `host_runtime/Cargo.toml`).

All 9 passes are strictly bounded by the three-tier mechanization triage and nine Human-Intent Redlines (`HIR-01`–`HIR-09`) established in [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md): forbidding blind `align(64)` bloat (`HIR-06`), forbidding swallowed observable failure points (`HIR-07`), and forbidding silent promotion of public exported functions to `pub const fn` (`HIR-08`).

## 3. 16 Clippy Pedantic & `rustc -D warnings` Output Contract Rules

`audit_rust0_masterpiece` runs [`AUDIT_RULES`](../../crates/gift-codegen/src/rust0_masterpiece.rs) (`R01`–`R16`) over supplied Rust source, and `audit_rust0_for_zone` appends `ZONE_A_RULES` (`ZA01`–`ZA03`), `ZONE_B_RULES` (`ZB01`–`ZB02`), or `ZONE_C_RULES` (`ZC01`–`ZC02`) per Three-Zone profile and reports all rule violations. The invoking entrypoint determines which files are audited.

<a id="rust0-audit-rules"></a>

| Rule ID | Diagnostic Code (`rust0_masterpiece.rs`) | Contract Dimension & RFC 2119 Normative Requirement |
| :-: | :--- | :--- |
| **`R01`** | `E-CGN-P1-UNSAFE` | Generated modules and crate roots **MUST** declare `#![forbid(unsafe_code)]`. |
| **`R02`** | `E-CGN-P1-UNSAFE-BLOCK` | Emitted code **MUST NOT** contain any `unsafe` token. |
| **`R03`** | `E-CGN-P1-SUPPRESSED-WARNING` | Emitted code **MUST NOT** contain `#[allow(...)]` or `#![allow(...)]`. |
| **`R04`** | `E-CGN-P1-UNWRAP-PANIC` | Emitted code **MUST NOT** contain `.unwrap(` or `.expect(`. |
| **`R05`** | `E-CGN-P1-INCOMPLETE-STUB` | Emitted code **MUST NOT** contain `todo!(`, `unimplemented!(`, `panic!(`, or `unreachable!(`. |
| **`R06`** | `E-CGN-P1-TRANSMUTE` | Emitted code **MUST NOT** contain `transmute` or dynamic-dispatch `dyn` tokens. |
| **`R07`** | `E-CGN-P1-NONDET-HASH` | Emitted code **MUST NOT** reference `HashMap`, `HashSet`, or `RandomState`. |
| **`R08`** | `E-CGN-P1-INTERMEDIATE-VEC` | Iterator pipelines **MUST NOT** retain intermediate `.collect::<Vec<` heap allocations. |
| **`R09`** | `E-CGN-P1-LINEAR-SCAN` | Hot paths **MUST NOT** retain unbounded `.iter().find(` linear scans. |
| **`R10`** | `E-CGN-P1-REDUNDANT-CLONE` | Read-only parameters prefer borrows and **MUST NOT** emit `.iter().cloned()`. |
| **`R11`** | `E-CGN-P1-ENUM-REPR` | Fieldless enums **MUST** carry `#[repr(u8)]` (compatible with `NonZero*` niche compression). |
| **`R12`** | `E-CGN-P1-LAYOUT-CONTRACT` | `unit` newtypes **MUST** carry `#[repr(transparent)]`; `design` state roots **MUST** carry `#[repr(C, align(64))]` (private records use descending natural alignment with zero padding). |
| **`R13`** | `E-CGN-P1-CONST-FN-MISSED` | Pure zero-argument constructors `pub fn new(` (respecting `HIR-08`) **MUST** promote to `pub const fn new(`. |
| **`R14`** | `E-CGN-P1-ERROR-NOSTD` | Error enums **MUST** implement `core::error::Error` + `core::fmt::Display` and mark rejection paths `#[cold]`. |
| **`R15`** | `E-CGN-P1-PEDANTIC-ATTR` | Pure / `Result`-returning functions **MUST** carry `#[must_use]`, and `pub const fn new()` **MUST** pair with `impl Default`. |
| **`R16`** | `E-CGN-P1-UNBALANCED-RUST` | Verifies delimiter balance and absence of trailing whitespace in emitted source; release manifest profiles are verified separately by workspace emission tests. |
| **`ZA01`** | `E-W2-NOSTD-REQUIRED` | Zone A (`core_domain`) crate roots **MUST** declare `#![no_std]`. |
| **`ZA02`** | `E-W2-STD-FORBIDDEN` | Zone A (`core_domain`) source **MUST NOT** reference `std::`, `extern crate std`, or `extern crate alloc`. |
| **`ZA03`** | `E-W2-UNWIND-FORBIDDEN` | Zone A (`core_domain`) source **MUST NOT** use `catch_unwind` or `AssertUnwindSafe`. |
| **`ZB01`** | `E-W2-UNWIND-FORBIDDEN` | Zone B (`app_workflow`) source **MUST NOT** use `catch_unwind` or `AssertUnwindSafe`. |
| **`ZB02`** | `E-W2-STD-IO-FORBIDDEN` | Zone B (`app_workflow`) source **MUST NOT** directly invoke `std::{process, fs, net, env}`. |
| **`ZC01`** | `E-CGN-ZONEC-UNWIND-POLICY` | If Zone C (`host_runtime`) uses `catch_unwind`, it **MUST** wrap calls in `run_panic_firewall`, explicitly declare `InProcessUnwindFirewall` / `panic = "unwind"`, and **MUST NOT** combine with `panic = "abort"`. |
| **`ZC02`** | `E-CGN-ZONEC-TAINT-BOUNDARY` | When Zone C (`host_runtime`) contains `fn main`, it **MUST** declare an `Untrusted<T>` ingress taint-isolation boundary. |

## 4. Verification Closure & Unified `T0`–`T3` Live Evidence Boundary

<a id="rust0-evidence-boundary"></a>

| Path | Current Evidence & Limitations (`T0`–`T3` Boundary) |
| --- | --- |
| Range Analysis & Emission | [CLI](../../bin/giftc/src/main.rs) (`giftc`, Wall 1) obtains interval records from `derive_verified_ranges` to select arithmetic paths; the current call chain does not yet run an independent Wall-2 step over the final emitted Rust artifact. |
| `giftc build --target rust0` | Uses the single-file emission entrypoint. `R01`–`R16` are covered by source-level unit tests (`T2` static gate); this CLI path emits directly. |
| `giftc eject` | Audits `core_domain/src/lib.rs` before writing. Three-Zone dependency topology and manifest `lto` settings are verified separately by [codegen tests](../../crates/gift-codegen/src/rust0_masterpiece.rs). |
| Independent Verification (`gift-verifier`) | [Trust Boundary](../../TRUST_BOUNDARY.md) defines the independent Wall-2 certificate entrypoint (`T0`/`T2`). Full binding to real build artifacts, end-to-end Gates 2–4, and `T3` certified extraction are tracked in [GAP-V3-01](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10). |

`proof_cert` comments in emitted source record the range-certificate identifier used by the emitter. Independent Wall-2 verdicts come strictly from certificates verified by `gift-verifier` against the bound input digest.

Ejection acceptance should consume emitted artifacts from an independent Rust workspace with pinned target, toolchain, optimization profile, and inputs, comparing Gift's accept, reject, and observable-effect outcomes. Cost claims for intervals, borrows, and reuse must state explicit assumptions (ownership/aliasing conditions, element/allocation model, target ABI, and stack limits), gather static or empirical evidence under that cost model, and accept resource budgets and behavioral equivalence independently. [Target execution acceptance](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

Local verification commands:

```sh
cargo test --locked -p gift-codegen
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target rust0 -o target/fib_rust0.rs
cargo run --locked -p giftc -- eject examples/v1_showcase/01_payment_ledger.gift -o target/ejected_ledger
rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings target/fib_rust0.rs -o target/libfib_rust0.rlib
```
