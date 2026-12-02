> **Language**: **English** | [简体中文](README.zh-CN.md)

# Gift

Gift is a statically checked systems programming language with a frozen **21-keyword** LL(1) grammar, inline specification contracts (`always`, `keep`, `never`), deterministic execution, and an independent zero-dependency certificate verifier (**Wall 2**). You state domain invariants directly inside your functions; the compiler verifies them, emits native executables, WebAssembly, or standalone `#![no_std]` `#![forbid(unsafe_code)]` Rust 2024 code, and produces a verifiable `GFC3-v1` certificate.

> **Falsifiable in 60 seconds:** Clone the repository, run `giftc doctor`, verify any example in `examples/v1_showcase/`, tamper with one arithmetic invariant or one byte of the `.gfc3` certificate, and confirm that the compiler or `gift-verifier` rejects it fail-closed.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/diagrams/rendered/G01_hero_architecture.dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/diagrams/rendered/G01_hero_architecture.light.svg">
    <img alt="Gift Single-Spine Compiler Pipeline and Dual-Wall Trust Boundary Architecture" src="docs/diagrams/rendered/G01_hero_architecture.light.svg" width="960">
  </picture>
</p>

## Why Gift: Pure-Intent Kernels vs. Hand-Written Defensive Rust

Gift uses **Selective Control**: you write plain domain rules (`always`, `keep`, `never`) with value semantics—no `'a` lifetimes, no `&mut`, no `;`, no `unsafe`, and no `Result`/`checked_*` ceremony. For `01_payment_ledger.gift`, `giftc eject` turns clean Gift source into a **3-crate, 7-file `#![no_std]` `#![forbid(unsafe_code)]` Rust workspace** (`116` lines in `core_domain/src/lib.rs` alone):

<table>
<tr>
<th>Gift Pure-Intent Kernel</th>
<th>Equivalent Hand-Written Deterministic Rust</th>
</tr>
<tr>
<td>

```gift
/// Double-entry account ledger.
type Ledger {
  from_bal: Int
  to_bal: Int
  total: Int
}

/// Transfers `amt` while conserving `total`.
fn transfer(l: Ledger, amt: Int) -> Ledger {
  always amt >= 0
  always l.from_bal >= amt
  never l.from_bal - amt < 0

  bind next = Ledger {
    ..l,
    from_bal: l.from_bal - amt,
    to_bal: l.to_bal + amt,
  }
  keep next.from_bal + next.to_bal == next.total
  next
}
```

</td>
<td>

```rust
#![no_std]
#![forbid(unsafe_code)]

#[repr(C)]
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct Ledger {
    pub from_bal: i64,
    pub to_bal: i64,
    pub total: i64,
}

#[repr(u8)]
pub enum DomainError {
    ArithmeticOverflow,
    ContractViolation,
}

pub fn transfer(
    ledger: Ledger,
    amount: i64,
) -> Result<Ledger, DomainError> {
    if amount < 0 || ledger.from_bal < amount {
        return Err(DomainError::ContractViolation);
    }
    let from_bal = ledger
        .from_bal
        .checked_sub(amount)
        .ok_or(DomainError::ArithmeticOverflow)?;
    if from_bal < 0 {
        return Err(DomainError::ContractViolation);
    }
    let to_bal = ledger
        .to_bal
        .checked_add(amount)
        .ok_or(DomainError::ArithmeticOverflow)?;
    let next = Ledger {
        from_bal,
        to_bal,
        total: ledger.total,
    };
    let sum = next
        .from_bal
        .checked_add(next.to_bal)
        .ok_or(DomainError::ArithmeticOverflow)?;
    if sum != next.total {
        return Err(DomainError::ContractViolation);
    }
    Ok(next)
}
```

</td>
</tr>
</table>

| Dimension | Gift (`v0.3.0`) | Hand-Written Rust (`rustc` alone) |
| :--- | :--- | :--- |
| **Authoring Surface** | **21 frozen keywords**; zero `'a`, `&mut`, `;`, `unsafe`, or `checked_*` noise; `..l` value updates; local `bind` inference (public boundaries keep explicit domain signatures for `GFI2` cutoff & `GFABI1`). | Full systems ceremony (`'a`, `&mut`, `Result`/`?`, manual `checked_sub`/`checked_add`, error enums, `#![no_std]`/`#![forbid(unsafe_code)]` setup). |
| **Determinism & Safety** | Domain `Int` / `Decimal<S>` (zero platform `usize`/`isize` in core), Zone A zero-heap `--strict`, deterministic `UpqVm`, isolated `Zone A <: Zone B <: Zone C`. | Silent release integer wrap / debug panic unless manually replaced with `checked_*`; arbitrary heap/float/ambient OS I/O allowed by default. |
| **Proofs & Independent Audit** | Inline `always`/`keep`/`never` checked by non-vacuity/anti-tautology VCs (`giftc verify`) plus an independent 0-dep Wall 2 verifier (`gift-verifier`, `GFC3-v1`). | Memory and type safety only; formal contract verification requires external provers (Kani, Verus, Prusti) with no standalone proof certificate format. |
| **Deployment & Exit Path** | Native binaries (`ELF64`, `Mach-O64`, `PE32+`), `Wasm32`, or `giftc eject` into zero-lock-in `#![no_std]` Rust 2024 Cargo workspaces. | Native `rustc` compilation directly, plus mature `crates.io` ecosystem & `1.0+` ABI stability (see [When Not to Use Gift](docs/concepts/WHEN_NOT_TO_USE_GIFT.md)). |

Verify `examples/v1_showcase/01_payment_ledger.gift` and independently audit its `GFC3-v1` certificate — tampering 1 byte fails closed in Wall 2:

```text
$ giftc verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/ledger.gfc3
giftc verify OK: examples/v1_showcase/01_payment_ledger.gift (2 fn(s), 4 obligation(s) proved, emitted target/ledger.gfc3 (508 bytes))

$ gift-verifier --verify-gfc3 target/ledger.gfc3 --artifact examples/v1_showcase/01_payment_ledger.gift
gfc3: ACCEPTED steps=2 vc_sha256=c8ee319f... attestation=0decb32f...

# Modify 1 character in the verified artifact and re-run Wall 2:
error: gfc3: REJECTED (TargetDigestMismatch) attestation=04afcebd...
```

## Three-Zone Selective Control

Gift separates pure decision logic from durable orchestration and external host I/O through an enforced zone boundary (see [System Architecture](ARCHITECTURE.md#3-three-zone-selective-control-and-rust-2024-zone-partition), [Constitution & Boundaries](spec/00_CONSTITUTION_AND_BOUNDARIES.md), and [Rust 2024 Zone Partition](docs/reference/RUST_2024_ZONE_PARTITION.md)):

- **Zone A (Core Decision — `core_domain`)**: Total, bounded stack, `never: CowClone` default; `#![forbid(unsafe_code)]`, zero ambient I/O; `Proven` evidence floor (fail-closed in `--strict`).
- **Zone B (Orchestration — `app_workflow`)**: Bounded loops, `PersistedCPS`, explicit `within` budgets; `#![forbid(unsafe_code)]`, `port`-mediated I/O; `Proven` or gated `Dst` evidence floor.
- **Zone C-Safe (Host Adapters — `host_runtime`)**: Safe host SDKs, sockets, storage drivers; `#![forbid(unsafe_code)]`, Panic Firewall + `Untrusted<T>` taint ingress; `Trust` evidence floor.
- **Zone C-UnsafeFFI (Quarantine — `host_ffi_quarantine`)**: Optional raw FFI, `PtrInt`, hardware/driver shims; `#![deny(unsafe_op_in_unsafe_fn)]` + `// SAFETY:`, sandboxed; `Trust` + Sandbox evidence floor.

## Ten-Industry Zero-Keyword Domain Coverage

Rather than adding domain-specific syntax or bloating the Wall 2 verifier, all ten major software industries map onto the same frozen 21-keyword surface (`+0` keywords, `+0` Wall 2 SLOC). See the [Domain Architecture Atlas](docs/domains/README.md) and [RFC-004](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) for the canonical cross-domain primitive matrix and library roadmap:

- [`D01` — Finance, Payments, Clearing, Treasury & Double-Entry Ledgers](docs/domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md): `std.decimal`/`Dec128`, `Outcome4`, `std.tx`, `std.outbox`, `std.reconcile`, CALM shards.
- [`D02` — Cloud Backend, SaaS, Microservices, Search, OLAP & CDC](docs/domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md): `std.auth`, `PersistedCPS`, `std.cron`, `std.ratelimit`, `std.outbox`, `StaleView<T>`.
- [`D03` — Cryptography, Security, LangSec, Post-Quantum & Privacy](docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md): `std.crypto` (`.text.gift_ct`), `std.secret`, total parsers, `gift-mk-crypto-ct`, `gift-mk-mpk-x86`.
- [`D04` — Embedded, Real-Time, Automotive, Aerospace & Robotics](docs/domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md): `std.unit`, `within` budgets, `std.mmio`, `std.ring`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`.
- [`D05` — E-Commerce, Supply Chain, Logistics, Travel & Bitemporal ERP](docs/domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md): `HoldLease<Q>`, `Bitemporal<T>`, `std.decimal`, `PersistedCPS`, `gift-mk-epoch-lens`.
- [`D06` — Scientific Computing, AI/ML Tensor Systems & Streaming Data](docs/domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md): `CORE-MATH` `F64`, `Tensor<T, Shape>`, `std.ai` (`Untrusted<AgentProposal>`), `gift-mk-gpu-spirv`.
- [`D07` — Game Engines, Real-Time Simulation, Spatial/CAD 3D & DSP](docs/domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md): `never: CowClone`, `FrozenTopologyArena`, `GSP2`/`GFTREC01` rollback, `BufLease`, `gift-mk-mach-wasm`.
- [`D08` — Healthcare, MedTech, Clinical Safety & Life Sciences](docs/domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md): `Phi<T, Purpose>`, `std.unit`, `std.decimal`, `ConsentPort`/`AuditPort`, `gift-mk-rtic-srp`.
- [`D09` — Telecom, 5G/NFV, High-Speed Networking, OS/eBPF & Storage](docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md): `PageLease<4096>`, `BufLease<S, N>`, `OrphanDmaTable`, `CausalFrame` `PCT-d`, `gift-mk-mpk-x86`.
- [`D10` — Local-First Apps, Reactive UI/Wasm, Mobile/Edge & DevTools](docs/domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md): `Crdt<S>`, `std.ui` (`< 16 KiB` Wasm-Det), `PersistedCPS`, `GFI2-GUA`, MCP 2.0.

## 60-Second Quickstart

Download signed prebuilt binaries from the [`v0.3.0` Release](https://github.com/anditwasso/gift/releases/tag/v0.3.0), or build from source with the pinned Rust toolchain in [`rust-toolchain.toml`](rust-toolchain.toml):

```sh
# 1. Build the compiler and isolated Wall 2 verifier
cargo build --locked -p giftc -p gift-verifier

# 2. Check environment health and toolchain readiness
cargo run --locked -p giftc -- doctor

# 3. Type-check and execute a double-entry payment ledger in the deterministic VM
cargo run --locked -p giftc -- check examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p giftc -- run examples/v1_showcase/01_payment_ledger.gift

# 4. Emit a GFC3-v1 certificate and verify it independently with Wall 2
cargo run --locked -p giftc -- verify examples/v1_showcase/01_payment_ledger.gift \
  --emit-gfc3 target/ledger.gfc3
cargo run --locked -p gift-verifier -- \
  --verify-gfc3 target/ledger.gfc3 \
  --artifact examples/v1_showcase/01_payment_ledger.gift

# 5. Eject a standalone #![no_std] Rust 2024 Cargo workspace (zero runtime lock-in)
cargo run --locked -p giftc -- eject examples/v1_showcase/01_payment_ledger.gift \
  -o target/ejected_ledger
```

For real-world business applications written in pure-intent Gift, explore [`examples/product_showcase/`](examples/product_showcase/) — **10 verified production applications** (`01`..`10`, 136 proved obligations) covering an i18n error catalog, order/inventory saga, multi-tenant RBAC, API rate limiter, webhook idempotency ledger, 3-way ledger reconciliation, clinical dosage safety, circuit breaker & retry saga, config schema validator, and multi-currency FX settlement. You can also edit and run Gift live in the browser via the 333 KB Wasm32 Playground ([`playground/index.html`](playground/index.html)).

## Documentation & Architecture Navigation

Browse the full [Documentation Hub](docs/README.md) organized by [Diátaxis](https://diataxis.fr/) and governed by the [Five-Plane Documentation Architecture](docs/governance/DOCS_ARCHITECTURE.md), or jump directly to the area you need:

| Area | Start Here |
| :--- | :--- |
| **Tutorials** *(learning-oriented)* | [5-Minute Quickstart](docs/tutorials/01_five_minute_quickstart.md) · [Your First Verified State Machine](docs/tutorials/02_your_first_verified_state_machine.md) · [Extended Quickstart](docs/tutorials/QUICKSTART.md) · [Browser Wasm Playground](playground/index.html) |
| **How-To Guides** *(task-oriented)* | [Embed Gift in Rust Cargo](docs/how-to/embed_gift_in_rust_cargo.md) · [Authoring Idiomatic Gift](docs/guides/AUTHORING_IDIOMATIC_GIFT.md) · [Codegen & Targets](docs/guides/CODEGEN_AND_TARGETS.md) · [Testing & Diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) |
| **Explanation** *(understanding-oriented)* | [When Not to Use Gift](docs/concepts/WHEN_NOT_TO_USE_GIFT.md) · [Language Philosophy & Selective Control](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Verification & Proof Matrix](docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [ADR-078: Permanent Rust Compiler](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [Compiler Architecture](docs/architecture/README.md) · [System Architecture](ARCHITECTURE.md) · [Trust Boundary](TRUST_BOUNDARY.md) |
| **Reference** *(lookup-oriented)* | [CLI Reference](docs/reference/CLI_REFERENCE.md) · [Toolchain & Profiles](docs/reference/TOOLCHAIN.md) · [Rust 2024 Zone Partition](docs/reference/RUST_2024_ZONE_PARTITION.md) · [v0.3.0 Release Notes](docs/releases/v0.3.0.md) · [System Snapshot](docs/generated/SYSTEM_SNAPSHOT.md) · [Benchmark Suite](benchmarks/README.md) |
| **Specifications & Diagrams** | [Clean Spec v1.0 Navigator](spec/README.md) · [LLM Authoring Contract](llms-spec.txt) · [30-Diagram Visual Architecture Hub (`G01`–`G30`)](docs/diagrams/README.md) · [Lean 4 Proof Suite](proofs/README.md) |
| **Active RFCs** | [RFC Process](rfcs/README.md) · [RFC-001 (Generics & Backends)](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002 (True GFC3 & Wall 2)](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003 (Runtime & C-ABI)](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004 (Ten-Domain Closure)](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005 (MECE Constitution)](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) |

## Honest Engineering Status & Verification Boundaries

Gift separates what is verified today from active engineering milestones and fundamental mathematical limits. Live crate counts, Wall 2 metrics, and theorem inventories are generated in [System Snapshot](docs/generated/SYSTEM_SNAPSHOT.md); active work is tracked in [Project Status](PROJECT_STATUS.md), [Open Gaps](OPEN_GAPS.md), and [Roadmap](ROADMAP.md).

Assurance tiers follow the strict lattice `T0 < L1 < L2 < L2.5 < L3` owned canonically in [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md#3-honest-assurance-matrix-verified-today-vs-tested-vs-open-t0t3): `T0` wire/constant parity plus 3-level Fractal MECE verification (`S1`–`S6` minimal orthogonal quotient and [`scripts/check_semantic_mece.py`](scripts/check_semantic_mece.py) enforcing 101/101 `OpCode` exhaustive coverage) and `L2` live `z3 4.8.12 + cvc5 1.0.3` / Wall-2 `GFC3-v1` checking (paired with the 6-submodule Rust-0 emitter in [`crates/gift-codegen/src/rust0/`](crates/gift-codegen/src/rust0/)) pass live; `L1` (`97` Lean 4 files, `1,789` theorems, `0 sorry`) runs live `lake build` in external CI ([`.github/workflows/lean4-and-mece-ci.yml`](.github/workflows/lean4-and-mece-ci.yml)) while local offline checks treat it as a static baseline; and `L2.5`/`L3` extraction and certified codegen remain open under [`GAP-V3-01`](OPEN_GAPS.md#1-active-engineering-gaps-v03---v10).

## Licensing & Contributions

Gift uses a **layered MECE open-source licensing architecture** enforced by [REUSE.toml](REUSE.toml) (REUSE 3.2) with full license texts in [`LICENSES/`](LICENSES/):

| Layer | Scope | License | Rationale |
| :--- | :--- | :--- | :--- |
| **Core Toolchain & Wall-2 TCB** | Compiler (`crates/*` except `gift-runtime`), Wall-2 verifier (`tcb/*`, `bin/*`), bootstrap (`compiler/*`), scripts & machine manifests (`scripts/*`, `spec/machine/*`) | **MPL-2.0** ([LICENSE](LICENSE)) | Weak file-level copyleft preserving the core language moat while allowing enterprise compliance |
| **User-Artifact Layer** | Standard library (`std/*`), runtime (`crates/gift-runtime/*`), `contracts/*`, `examples/*`, `benchmarks/*`, `playground/*`, and compiler-generated / ejected `rust0` outputs | **Apache-2.0 WITH LLVM-exception** ([Apache-2.0](LICENSES/Apache-2.0.txt) · [LLVM-exception](LICENSES/LLVM-exception.txt)) | Zero copyleft contagion for proprietary commercial products linking or distributing compiled artifacts |
| **Formal Proof Suite** | Mechanized Lean 4 proofs (`proofs/lean4/*`) | **Apache-2.0** ([Apache-2.0](LICENSES/Apache-2.0.txt)) | 100% compatible with the upstream Lean 4 and Mathlib ecosystem |
| **Documentation & Specifications** | Documentation, normative prose specs, and ADRs (`docs/*`, `spec/*.md`, `*.md`) | **CC-BY-4.0** ([CC-BY-4.0](LICENSES/CC-BY-4.0.txt)); embedded code snippets also under **MIT-0** ([MIT-0](LICENSES/MIT-0.txt)) / **Apache-2.0** | Open attribution for prose with frictionless snippet reuse |

Contributions require accepting the Individual or Corporate Contributor License Agreement in [CLA.md](CLA.md) alongside DCO sign-off. See [NOTICE](NOTICE) and [CITATION.cff](CITATION.cff) for attribution and citation metadata.
