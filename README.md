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

## Intent Source vs. Deterministic Rust-0 Output

Write a concise double-entry transfer in pure-intent syntax with anonymous contracts, record spread, and polymorphic `print`:

<table>
<tr>
<th>Gift Pure-Intent Source</th>
<th>Emitted Rust-0 Core (<code>#![no_std]</code>, 0 deps)</th>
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
  always: amt >= 0
  always: l.from_bal >= amt
  never: l.from_bal - amt < 0
  bind next = Ledger {
    ..l,
    from_bal: l.from_bal - amt,
    to_bal: l.to_bal + amt,
  }
  keep: next.from_bal + next.to_bal == next.total
  next
}

fn main() {
  bind l = Ledger { from_bal: 1000, to_bal: 250, total: 1250 }
  bind settled = transfer(l, 150)
  print(settled.to_bal)
}
```

</td>
<td>

```rust
#![no_std]
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ledger {
    pub from_bal: i64,
    pub to_bal: i64,
    pub total: i64,
}

#[must_use]
pub fn transfer(l: Ledger, amt: i64) -> Result<Ledger, DomainError> {
    if amt < 0 || l.from_bal < amt {
        return Err(DomainError::invalid_input());
    }
    let from_bal = l.from_bal.checked_sub(amt).ok_or_else(DomainError::overflow)?;
    let to_bal = l.to_bal.checked_add(amt).ok_or_else(DomainError::overflow)?;
    let next = Ledger { from_bal, to_bal, total: l.total };
    if next.from_bal.checked_add(next.to_bal) != Some(next.total) {
        return Err(DomainError::contract_violation());
    }
    Ok(next)
}
```

</td>
</tr>
</table>

Drop the debit (`..l, to_bal: l.to_bal + amt` without subtracting `amt` from `from_bal`) and run `giftc verify`:

```text
error[E-VER-CONTRADICTION]: postcondition is falsifiable
  --> ledger.gift:18:3
   |
13 |   bind next = Ledger { ..l, to_bal: l.to_bal + amt }
   |                        --- source balance not debited
18 |   keep: next.from_bal + next.to_bal == next.total
   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ invariant broken
   |
   = witness: l.from_bal = 1000, l.to_bal = 250, l.total = 1250, amt = 150
              => next.from_bal + next.to_bal = 1400 != 1250
   = note: Wall 2 certificate emission aborted (fail-closed)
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

Requires the pinned Rust toolchain in [`rust-toolchain.toml`](rust-toolchain.toml).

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

For real-world business applications written in pure-intent Gift, explore [`examples/product_showcase/`](examples/product_showcase/) — 5 production-oriented examples covering an i18n error catalog, an order/inventory saga, multi-tenant RBAC, an API rate limiter, and a webhook idempotency ledger.

## Documentation & Architecture Navigation

Browse the full [Documentation Hub](docs/README.md) organized by [Diátaxis](https://diataxis.fr/) and governed by the [Five-Plane Documentation Architecture](docs/governance/DOCS_ARCHITECTURE.md), or jump directly to the area you need:

| Area | Start Here |
| :--- | :--- |
| **Tutorials** *(learning-oriented)* | [5-Minute Quickstart](docs/tutorials/01_five_minute_quickstart.md) · [Your First Verified State Machine](docs/tutorials/02_your_first_verified_state_machine.md) · [Extended Quickstart](docs/tutorials/QUICKSTART.md) |
| **How-To Guides** *(task-oriented)* | [Embed Gift in Rust Cargo](docs/how-to/embed_gift_in_rust_cargo.md) · [Authoring Idiomatic Gift](docs/guides/AUTHORING_IDIOMATIC_GIFT.md) · [Codegen & Targets](docs/guides/CODEGEN_AND_TARGETS.md) · [Testing & Diagnostics](docs/guides/TESTING_AND_DIAGNOSTICS.md) |
| **Explanation** *(understanding-oriented)* | [Language Philosophy & Selective Control](docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [Verification & Proof Matrix](docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [Compiler Architecture](docs/architecture/README.md) · [System Architecture](ARCHITECTURE.md) · [Trust Boundary](TRUST_BOUNDARY.md) |
| **Reference** *(lookup-oriented)* | [CLI Reference](docs/reference/CLI_REFERENCE.md) · [Toolchain & Profiles](docs/reference/TOOLCHAIN.md) · [Rust 2024 Zone Partition](docs/reference/RUST_2024_ZONE_PARTITION.md) · [System Snapshot](docs/generated/SYSTEM_SNAPSHOT.md) · [Benchmark Suite](benchmarks/README.md) |
| **Specifications & Diagrams** | [Clean Spec v1.0 Navigator](spec/README.md) · [LLM Authoring Contract](llms-spec.txt) · [30-Diagram Visual Architecture Hub](docs/diagrams/README.md) · [Lean 4 Proof Suite](proofs/README.md) |
| **Active RFCs** | [RFC Process](rfcs/README.md) · [RFC-001 (Generics & Backends)](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002 (True GFC3 & Wall 2)](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003 (Runtime & C-ABI)](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004 (Ten-Domain Closure)](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005 (MECE Constitution)](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) |

## Honest Engineering Status & Verification Boundaries

Gift separates what is verified today from active engineering milestones and fundamental mathematical limits. Live crate counts, Wall 2 SLOC, and theorem inventories are generated in [System Snapshot](docs/generated/SYSTEM_SNAPSHOT.md); active work is tracked in [Project Status](PROJECT_STATUS.md), [Open Gaps](OPEN_GAPS.md), and [Roadmap](ROADMAP.md).

| Status | Scope & Concrete Evidence |
| :--- | :--- |
| **Verified Today (`v0.2.0`)** | **27-Crate Dual-Wall Workspace**: 12 Wall 1 compiler/runtime crates (`giftc`, `gift-syntax`, `gift-ir`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, `gift-ops-core`, `gift-ops`) physically isolated from 15 Wall 2 TCB crates.<br>**Independent Wall 2 Verifier**: Standalone `gift-verifier` (`#![no_std]` core, `#![forbid(unsafe_code)]`, 0 external dependencies) with 12 domain microkernels and fail-closed `GFC3-v1` header/digest/step checking.<br>**Z3 SMT & Deterministic VM**: Deterministic `UpqVm` with deny-by-default `CapabilityGate`, Z3 SMT-LIB2 solver integration under deterministic `rlimit` budgets, and multi-target emission (`cranelift-exe`, ELF64, Mach-O64, PE32+, Wasm32, AArch64, RISC-V 64, SPIR-V, and Rust-0 ejection).<br>**Static Lean 4 Proof Bundle**: 96 Lean 4.36.0 abstract model modules (1,775 static Lean theorems, 0 `sorry`, 0 custom axioms; [Theorem Index](proofs/THEOREM_INDEX.md)) paired with automated **T0** byte-for-byte wire-constant parity between Rust TCB crates and Lean. |
| **In Progress (`v0.3` -> `v1.0`)** | **Full VC Lowering (`GAP-V3-01`)**: Lowering arbitrary source `always`/`keep`/`never` contracts to complete SMT + Wall 2 Gates 2–4 discharge on real compiler artifacts (see [RFC-002](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md)).<br>**Non-Scalar Types & Generics**: Full monomorphized `I8..U128`, `F32`/`F64`, payload-carrying enums, slices, and generic standard library execution beyond `I64` scalars (see [RFC-001](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md)).<br>**Level 3 / T3 Refinement**: Mechanical Rust-to-Lean extraction (e.g., Charon/Aeneas) connecting executable Rust compiler and verifier crates directly to Lean semantics.<br>**Native Cross-OS CI & Ops**: Native macOS ARM64 / Windows x86-64 hardware runners (`GAP-V1-01`), live persistent backends for `gift-ops` (`GAP-V3-04`), and DAP debugger subcommand. |
| **Hard Theoretical Limits** | **Undecidability (Rice / `QF_NIA`)**: Nonlinear integer arithmetic and general halting are undecidable; under deterministic budgets, solvers return `Unknown` (fail-closed) rather than assuming `True`.<br>**Constant-Time Threat Model**: `.text.gift_ct` removes secret-dependent branches and memory indices in the program-counter model; it relies on hardware DIT/DOITM/Zkt and does not defeat transient-execution or physical power/EM attacks.<br>**Model vs. Silicon**: Level 1 Lean models prove abstract specification consistency; they do not prove bug-free execution of the host Rust compiler, OS kernel, or CPU hardware. |

## Licensing

Source code and executable artifacts are licensed under **MPL-2.0** ([LICENSE](LICENSE)). Specifications and documentation are licensed under **CC-BY-4.0** (see [REUSE.toml](REUSE.toml), [NOTICE](NOTICE), and [CITATION.cff](CITATION.cff)).
