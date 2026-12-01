# Gift System Architecture

This document defines the runtime/compiler structure of Gift's **Star-11** workspace (`Cargo.toml`). Live per-crate dependencies, lockfile package totals, and Wall 2 SLOC numbers are deterministically projected in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) rather than duplicated here.

## 1. Star-11 Dual-Wall Topology

Gift physically partitions the 27-crate workspace into two strictly separated trust walls enforced by [`scripts/check_star11_dag.py`](scripts/check_star11_dag.py) (`just dag`) and [`scripts/check_tcb_sloc.py`](scripts/check_tcb_sloc.py) (`just sloc`):

- **Wall 1 (Compiler, Runtime & Developer Tooling — `12` crates)**: Parsing (`gift-syntax`), shared `128`-bit GPQ-SSA `UpqNode` IR and optimization passes (`gift-ir`), bidirectional type/effect/ownership/verification passes (`gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`), multi-target emission (`gift-codegen`), deterministic VM runtime (`gift-runtime`), LSP/MCP server (`gift-lsp`), ops engine (`gift-ops-core`), and developer CLIs (`bin/giftc`, `bin/gift-ops`). Wall 1 MAY enable audited third-party crates (such as Cranelift, Wasm encoder/parser, `egg`, `blake3`, `clap`, `miette`, `serde`, `toml`, `lsp-types`) via explicit Cargo features in [Cargo.lock](Cargo.lock).
- **Wall 2 (Isolated Trusted Computing Base — `15` crates, `0` external deps)**: `crates/gift-tcb-core` (out-degree `0`, `#![no_std]`), `12` domain `#![no_std]` microkernels (`tcb/gift-mk-*`), `tcb/gift-verdict-mux` (`#![no_std]`), and the standalone CLI `bin/gift-verifier`. Wall 2 has **zero path from Wall 1** and **zero third-party crate dependencies**. All 27 first-party crate entrypoints enforce `#![forbid(unsafe_code)]`.

```text
Wall 1 (Untrusted Compiler & Runtime)          Wall 2 (Isolated TCB Island, 0 External Deps)
-------------------------------------          ---------------------------------------------
bin/giftc ──> crates/gift-{syntax,typeck,      bin/gift-verifier
               mem,effect,verify,codegen,         ├──> tcb/gift-verdict-mux (#![no_std])
               runtime,lsp} ──> gift-ir           ├──> 12 × tcb/gift-mk-*   (#![no_std])
bin/gift-ops ─> gift-ops-core ─> gift-ir          └──> crates/gift-tcb-core (#![no_std], out=0)
                     (Zero dependency edges cross from Wall 1 into Wall 2)
```

## 2. Execution, Compilation, and Verification Planes

| Subsystem | Role | Normative & Source Owners |
| --- | --- | --- |
| **Syntax & Core IR** | 21-word unambiguous LL(1) surface grammar (`k = 1`, zero operator ambiguity) and `128`-bit `UpqNode` SSA IR with deterministic `BTreeMap`/`BTreeSet` containers | [Grammar Spec](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [IR Spec](spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`crates/gift-ir`](crates/gift-ir/) |
| **Three-Zone Model** | Zone A (`core_m0` pure bounded kernel), Zone B (managed effectful workflows), Zone C (explicit capability-gated host/FFI `port` boundary) | [Semantics](spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [Memory/Linear](spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| **Code Generation & Interop** | Direct ELF64 / PE32+ / Mach-O64 / RV64 / Wasm32 / SPIR-V / Rust-0 emitters, Cranelift ELF object backends, `giftc eject` 3-Zone workspace, and `giftc bindgen` (`rust`, `ts`, `py`, `wit`) | [Backends & ABI](spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [Codegen Guide](docs/guides/CODEGEN_AND_TARGETS.md) · [`crates/gift-codegen`](crates/gift-codegen/) |
| **Runtime & Simulation** | Deterministic `UpqVm`, deny-by-default `CapabilityGate` (`--allow-{net,fs,clock,env,ai}`), `GFTREC01` time-travel traces, and `--verify-diff` differential oracle | [Runtime & CLI Spec](spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`crates/gift-runtime`](crates/gift-runtime/) |
| **Independent Verification** | `GFC3-v1` proof certificate commitment verification (Gate 1) + 4-gate domain microkernels & fail-closed verdict mux | [Verification Spec](spec/06_VERIFICATION_AND_WALL2_TCB.md) · [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |

### Assembly, identity and invalidation

For a configured port binding, validate one selected provider against the declared interface and capability budget. Keep the assembly decision at its owner and derive manifests or graphs from it. A deployment or diagram view can propose a change to the assembly but applies it only through a reviewed and validated source transaction. Real provider resolution, denial and readback belong to [production acceptance](OPEN_GAPS.md#historical-obligation-routing).

Preserve semantic identities across projection and code generation. Digests commit to a particular representation or revision. Identity, content digest and evidence cache key therefore have distinct fields. Cache reuse must bind the source revision, tool and policy versions, applicable configuration and evidence inputs. Dependency invalidation follows the interface facts actually consumed, including type, effect or proof facts when they affect a consumer. [Current compiler paths](docs/architecture/README.md)

When reviewing removal or a cross-module transformation, use the checked symbol and dependency graph. Exported names, foreign symbols and persisted state or decoder versions are reachability roots even when no local call references them. Check shadowing and conflicts, migrate dependent callers, and verify type, effect, stored-state and ABI compatibility before changing the authoritative source. Multi-file changes to a published boundary need an atomic integration or a staged compatibility transition whose incomplete states can be recovered. [Delivery acceptance](OPEN_GAPS.md#historical-obligation-routing)

## 3. Build Profiles and Feature Lanes

Wall 1 includes direct emitters and delegates selected targets to feature-gated backends. The [toolchain reference](docs/reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep) shows package-level feature selections and their actual dependency closures. Use the [workspace snapshot](docs/generated/SYSTEM_SNAPSHOT.md#workspace-topology) to locate each feature's declaring manifest.

## 4. Canonical References

- End-to-end compilation pipeline atlas & 5-kernel algebra: [docs/architecture/README.md](docs/architecture/README.md)
- Normative language & VM contract: [Clean Spec v1.0](spec/README.md)
- Machine-readable workspace boundary manifest: [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)
- Architectural Decision Records (`ADR-056..077`): [docs/adr/README.md](docs/adr/README.md)
- Live crate/dependency/SLOC matrix & CLI target catalog: [docs/generated/SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md)
