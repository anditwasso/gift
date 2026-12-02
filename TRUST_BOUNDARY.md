> **Language**: **English** | [简体中文](docs/i18n/zh-CN/TRUST_BOUNDARY.md)

# Gift Trust Boundary & Security Audit Manual

Gift separates **untrusted compiler and runtime convenience (Wall 1)** from **independent cryptographic and semantic verification (Wall 2)**. Wall 1 (`12` workspace crates; external transitive packages pinned in [Cargo.lock](Cargo.lock)) MAY use audited third-party dependencies behind feature gates. Wall 2 (`15` workspace crates) MUST remain air-gapped from Wall 1, dependency-free (`0` external crates), `#![no_std]` on library crates, `#![forbid(unsafe_code)]`, panic-free, and free of inline `#[cfg(test)]` blocks in `src/` ([Clean Spec §6](spec/06_VERIFICATION_AND_WALL2_TCB.md)). For the full six-layer runtime defense stack, STRIDE matrix, and post-quantum cryptography posture, see [Security & Threat Model Reference](docs/reference/SECURITY_AND_THREAT_MODEL.md) and [RFC-005: MECE Concept Boundary Constitution](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).

## 1. Wall 1 vs. Wall 2 Independent TCB Boundary

Two mechanical CI gates enforce the Dual-Wall topology on every change (exact measured SLOC and dependency closures live in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology)):

- **`just dag`**: Inspects `cargo metadata --no-deps` to enforce zero workspace cycles, zero dependency paths from Wall 1 (including `giftc` and `gift-ops`) into Wall 2, zero out-degree on `gift-tcb-core` (`E-TCB-OUT-DEGREE`), **zero third-party crate dependencies on Wall 2**, `#![forbid(unsafe_code)]` on every Wall 2 crate, and `#![no_std]` on every Wall 2 library crate.
- **`just sloc` (`scripts/check_tcb_sloc.py`)**: Enforces hard security invariants (`0` external deps, `#![no_std]` on library crates, `#![forbid(unsafe_code)]`, `0` inline tests in `src/`) and records live non-empty, non-comment Rust line counts across all `15` Wall 2 crates in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) with zero arbitrary line ceilings:

| Wall 2 Component | Crate Path(s) | Minimal Verification Scope | Hard Security & Safety Attributes |
| :--- | :--- | :--- | :--- |
| TCB Root & `GFC3-v1` Core | [`crates/gift-tcb-core`](crates/gift-tcb-core/) | `GFC3-v1` proof checker, `I256`, `Sha256` | `#![no_std]`, `#![forbid(unsafe_code)]`, out-degree `0` |
| 4-Gate Fail-Closed Verdict Mux | [`tcb/gift-verdict-mux`](tcb/gift-verdict-mux/) | 4-gate bitmask & receipt aggregation | `#![no_std]`, `#![forbid(unsafe_code)]`, unified `artifact_sha256` |
| Standalone Verifier CLI | [`bin/gift-verifier`](bin/gift-verifier/) | Offline CLI runner & tamper gate | `std` CLI only, `#![forbid(unsafe_code)]` |
| 12 Domain Microkernels | `tcb/gift-mk-*` | Disjoint `mk_mask` bits `1..=12` | `#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps |

### 4-Gate Verification Pipeline, Bitmasks & `GFC3-v1` Certificate Binding

`gift-verifier` ([bin/gift-verifier/src/main.rs](bin/gift-verifier/src/main.rs)) aggregates four disjoint gates through `gift-verdict-mux`:

- **Gate 1 (`gift-tcb-core`)**: Parses `GFC3-v1 Raw` certificates fail-closed, rejects trust-hole opcodes (`GfcRule::TrustHole`), verifies dual-witness `OP_ANTI_TAUT` (`w_sat` + `w_viol`, `E-GFC3-MISSING-ANTI-TAUT`) and one-hot `OP_RES_CONS`, enforces bounded step quota `16 * (48 + payload_len)`, and checks SHA-256 artifact commitment.
- **Gate 2 (`src-za`, `memir`)**: Verifies Zone A totality, linear/MVS-2A ownership invariants, and the 16 KiB Zone A static stack ceiling (`E-MEM-STACK-BOUND`).
- **Gate 3 (`mach-{x86,a64,rv64,wasm}`, `mpk-x86`, `crypto-ct`, `gpu-spirv`)**: Verifies emitted machine code, Wasm memory bounds, MPK trampolines, `.text.gift_ct` constant-time non-interference, and SPIR-V compute safety.
- **Gate 4 (`epoch-lens`, `mmio-svd`, `rtic-srp`)**: Verifies hot-upgrade schema lenses, SVD register bounds, and embedded RTIC/SRP priority ceilings.
- **Bitmask & Receipt Sealing**: The 13 active TCB bits (1 core + 12 microkernels) bind `mk_mask = 0x1fff` with reserved bits `0xE000` required zero; extension slots bind `ext_mask` bits `0..3` with `0xFFF0` required zero (`E-MUX-EXT-MASK`). `VerdictMux::finalize` requires distinct `GateId`s, sealed receipts (`SealedGateReport`, preventing `E-TCB-SELF-CERT`), and one identical `artifact_sha256` across all four gates before emitting `OverallVerdict::Accepted`.

## 2. Dual Taint Lattice, `S1–S4` Evidence Ratchet & Zone C Subdomain Boundary

### 2.1 Dual Taint Lattice (`CryptoSecret`, `PrivacyPhi`, `Untrusted`, `Clean`)

Gift separates cryptographic secrecy, regulated privacy, and ingress integrity into orthogonal information-flow classes ([Security & Threat Model §3](docs/reference/SECURITY_AND_THREAT_MODEL.md)):

| Security Class | Carrier & Mechanism | Primary Boundary Enforcement |
| :--- | :--- | :--- |
| **`CryptoSecret`** | `Secret<T>` (`std.secret`), `.text.gift_ct`, `SecretArena` | Rejects secret-dependent branches/indexing/division (`gift-mk-crypto-ct`), blocks persistence and logging (`E-SEC-EXPOSE-CPS`, `E-SEC-PC-PERSIST`, `E-OBS-SECRET-LEAK`), bans `GFABI1` export (`E-ABI-SECRET-EXPORT`), and enforces `ACTIVE_CT_LEASES == 0` quiesce + anti-DSE zeroization. |
| **`PrivacyPhi`** | `Phi<T, Purpose>` (`private(_)` payload, omitted raw `Codec`, redacted `Debug`) | Allows normal clinical/enterprise branching and encrypted persistence while blocking raw field access (`E-VIS-PRIVATE-FIELD`) and unredacted wire/log egress (`E-CAP-NO-CODEC`) unless mediated by explicit `ConsentPort`/`AuditPort` combinators. |
| **`Untrusted`** | `Untrusted<T>` (Zone C ingress wrapper) | Quarantines all external payloads from Zone A (`E-ZONE-BOUNDARY`) until validated by a bounded single-pass recognizer (`MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`). |
| **`Clean`** | Validated Zone A/B domain values (`Decimal<S>`, SI `unit`, bounded types) | Eligible for Zone A invariant checking (`always`/`keep`/`never`) and `GFC3-v1` proof export. |

### 2.2 `S1–S4` Cross-Zone Seams & Monotone Evidence Ratchet

Execution domains obey the unidirectional call law `ZoneA <: ZoneB <: ZoneC` (with `PolyZone` erased at monomorphization; residual `PolyZone` fails closed with `E-ZONE-BOUNDARY`). Evidence follows the strict lattice **`Trust ⊑ Dst ⊑ Proven`** with monotone composition `ev(A ∘ B) = min(ev(A), ev(B))` — upgrading `Trust` or `Dst` to `Proven` without an independent Wall 2 receipt is rejected (`E-VER-LAUNDER`, `E-VER-EVIDENCE-LAUNDERING`, `E-TCB-SELF-CERT`):

| Seam | Direction | Mandatory Mechanical Contract & Ratchet Rule |
| :--- | :--- | :--- |
| **`S1` Ingress Seam** | `ZoneC -> ZoneB` | Wraps all external returns in `Untrusted<T>`, enforces bounded decoding, and converts any foreign unwind/panic into `Outcome4::HALT` via the Panic Firewall. |
| **`S2` Validation Seam** | `ZoneB -> ZoneA` | Strips `Untrusted<T>` only through total validation, passes pure bounded values into Zone A kernels, and enforces the evidence ratchet (`ev = min`) with zero proof laundering. |
| **`S3` Effect Dispatch Seam** | `ZoneB -> ZoneC-Safe` | Dispatches exclusively through typed `port` interfaces gated by orthogonal `OsRuntime` capability bits (`CapabilityPolicy`), `within` budgets, and monotonic fencing tokens. |
| **`S4` Foreign Quarantine Seam** | `ZoneC-Safe -> ZoneC-UnsafeFFI` | Crosses `GFABI1`/`GFPORT1` with `ZERO-PAD-INVARIANT`, forbids `ZstLinear`/`ZstErased` (`E-ABI-LINEAR-ZST-FORBIDDEN`) and `Secret<T>` export (`E-ABI-SECRET-EXPORT`), and confines `PtrInt` (`E-ZONE-PTRINT-FORBIDDEN`). |

### 2.3 `ZoneC-Safe` vs. `ZoneC-UnsafeFFI` Trust Boundary

Zone C is physically partitioned into two disjoint subdomains with zero privilege escalation:

- **`ZoneC-Safe` (`host_runtime`)**: Enforces `#![forbid(unsafe_code)]`; hosts safe Rust adapters, capability-gated OS/network/storage `port` bridges, and structured protocol parsers (`std.http`, `std.sql`, `std.events`).
- **`ZoneC-UnsafeFFI` (`host_ffi_quarantine` & L0 adapters)**: Isolates `extern "C"`, assembly, `PtrInt`, OS memory-protection syscalls (`gift-secret-mem`), and raw C-ABI entrypoints (`gift-ffi-bridge`). Enforces `#![deny(unsafe_op_in_unsafe_fn)]`, per-block `// SAFETY:` proofs, `catch_unwind` with a sticky `poisoned` latch, and sandbox isolation (`Wasm-Det`/`RLBox` or hardware `MPK+Seccomp`/`CHERI`).

## 3. Honest Assurance Matrix: Verified Today vs Tested vs Open (T0–T3)

Gift enforces a strict five-tier assurance lattice — **`T0`** (Wire/Constant Parity) `<` **`L1`** (Abstract Lean 4 Models, 3-axiom cap: `propext`, `Classical.choice`, `Quot.sound`) `<` **`L2`** (Live SMT Portfolio & Independent Wall 2 Certificate Checking) `<` **`L2.5`** (Charon/Aeneas Rust-to-Lean TCB Extraction) `<` **`L3`** (Certified Backend Refinement & Live `lake build` CI) — so abstract models are never conflated with binary refinement (see [Verification & Proof Matrix](docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md), [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md), and [OPEN_GAPS.md](OPEN_GAPS.md)):

| Tier | Status | Scope & Concrete Mechanical Evidence |
| :---: | :---: | :--- |
| **Tier T0** | **LIVE / PASS** | **Wire & Constant Parity (`scripts/verify_l25_tcb_equivalence.py`)**: Automated byte-exact parity across wire constants, opcodes, bitmasks, and domain-separation tags between Rust Wall 2 TCB crates and Lean 4.<br>**3-Level Fractal MECE & TCB Isolation**: [`scripts/check_semantic_mece.py`](scripts/check_semantic_mece.py) verifies the `S1`–`S6` minimal orthogonal quotient and 101/101 `OpCode` exhaustive coverage; `just dag` and `just sloc` enforce zero Wall 1 -> Wall 2 edges, `0` external Wall 2 deps, `#![no_std]`/`#![forbid(unsafe_code)]`, and `0` inline tests in Wall 2 `src/`. |
| **Tier L1** | **STATIC BASELINE / EXT CI** | **Abstract Lean 4 Proof Suite**: `96` `.lean` files containing `1,775` public theorems with `0 sorry` and `0` custom axioms ([AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean), [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)). Live `lake build` executes in external GitHub Actions CI ([`.github/workflows/lean4-and-mece-ci.yml`](.github/workflows/lean4-and-mece-ci.yml)); offline local checks treat `L1` as a static baseline. |
| **Tier L2** | **LIVE / PASS** | **Live SMT Portfolio & Wall 2 `GFC3-v1` Checking**: Live `z3 4.8.12 + cvc5 1.0.3` `SolverPortfolio` paired with standalone `gift-verifier --verify-gfc3` enforcing dual-witness `OP_ANTI_TAUT`, one-hot `OP_RES_CONS`, `GfcRule::TrustHole` rejection, and SHA-256 artifact binding across `7` `v1_showcase` apps, `10` `examples/product_showcase/` applications (`136` proved obligations), `58/58` `std/` modules, `10/10` pure-intent `compiler/` bootstrap (4-target parity `108`), the 6-submodule Rust-0 emitter ([`crates/gift-codegen/src/rust0/`](crates/gift-codegen/src/rust0/)), and the live 333 KB Wasm32 Playground (`playground/gift_wasm_client_bg.wasm`).<br>**4-Gate Microkernel Suites & Differential Oracle**: `gift-verifier --gates` / `--self-test` (`mk_mask = 0x1fff`), `giftc build --verify-diff`, and 64-vector Red-Team suite (`just spec-check`). |
| **Tier L2.5** | **OPEN (`GAP-V3-01`)** | **Charon/Aeneas Rust-to-Lean TCB Extraction**: Mechanical extraction connecting executable Rust Wall 2 TCB crates to Lean semantics is **OPEN** and not claimed today. |
| **Tier L3** | **OPEN (`GAP-V3-01`)** | **Certified Backend & Live `lake build` CI**: End-to-end certified compiler backend bisimulation, live `lake build` CI enforcement, native macOS/Windows CI runners (`GAP-V1-01`), and live persistent `gift-ops` backends (`GAP-V3-04`) remain **OPEN**; tracked in [OPEN_GAPS.md](OPEN_GAPS.md). |

### Explicit Out-of-Scope Non-Goals

In line with [Security & Threat Model §7](docs/reference/SECURITY_AND_THREAT_MODEL.md), software verification in Gift does **not** defend against physical power/EM side channels (SPA/DPA), microarchitectural transient execution (Spectre/Meltdown/MDS), Rowhammer/DRAM bit flips, a compromised host OS kernel/hypervisor/silicon root, or unchecked memory corruption inside unsandboxed Zone C foreign C/C++ libraries. Report suspected vulnerabilities privately per [SECURITY.md](SECURITY.md).
