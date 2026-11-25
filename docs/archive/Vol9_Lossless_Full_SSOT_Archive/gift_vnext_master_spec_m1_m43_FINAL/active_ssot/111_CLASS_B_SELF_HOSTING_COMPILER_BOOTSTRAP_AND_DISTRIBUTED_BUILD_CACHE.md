# 111. Class B Swappable Internals (Track B9): Self-Hosting Compiler Bootstrap, Content-Addressed Distributed Build/Proof Cache & 10M-LOC Enterprise Monorepo Scaling (Gift v1.5 / v2.0)

> **Document ID:** `111_CLASS_B_SELF_HOSTING_COMPILER_BOOTSTRAP_AND_DISTRIBUTED_BUILD_CACHE.md`  
> **Milestone:** M43 — Class B Swappable Internals, Track B9 (Pure Design Only — Zero Implementation Code)  
> **Target Release:** Gift v1.5 (Distributed Build/Proof CAS + 10M-LOC Sparse LSP) · Gift v2.0 (3-Stage Self-Hosting Bootstrap + `GFVM1` DDC Release Gate)  
> **Status:** Normative Class B Post-v1.0 Architecture Specification (`edition = "2026"`, Strictly Preserving Frozen Class A1–A28 Locks)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4 *Trusting Trust* 3-Way Differential Compilation & SLSA L3/L4 Supply Chain)  
> - `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (5-Tier Target-Independent IR: `L0-HIR` / `L1-CIR` / `L1-MemIR` / `M0-ANF` / `GFIR1`)  
> - `47_BACKEND_STRATEGY_RUST0_VS_LLVM_CRANELIFT_C23_WASM.md` (Multi-Backend Codegen Diversity: Rust-0, LLVM, Cranelift, C23, Wasm)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (Salsa 2022 Query DAG, `P1.0` Fixed-Point Name Resolution, `GFI1 v2` Binary Interface, `gift.lock v2`)  
> - `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` (`gift-vm` `GFVM1` Register Bytecode VM & Path C Zero-`rustc` DDC Oracle)  
> - `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Dual-Wall Trust Model, Closed Wall 2 `{syn, sha2}` TCB, `GFC1 v2` Proof-Carrying Certificates)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Frozen Class A SSOT & `gift.diag.v1` Registry)  
> - `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (Pass-by-Pass Simulation & Bit-Exact Compilation Semantics)  
> **Surface & TCB Cost:** `+0` global keywords (`30`), `+0` `@` attributes (`0`), `+0` top-level constructs (`7`), `+0` EBNF productions (`169`), `+0 LOC` / `+0` crates to Wall 2 `{syn, sha2}` TCB, **zero implementation code**.

---

## 0. Executive Architecture & Class A / Class B Boundary Contract

Gift v1.0 ships with a Rust-implemented Stage 0 compiler (`giftc`), local Salsa 2022 incremental compilation, `GFI1 v2` interface stubs, `GFVM1` bytecode execution, and the minimal `{syn, sha2}` Wall 2 proof verifier. Milestone 43 Track B9 designs the **Class B Swappable Internal Infrastructure** for Gift v1.5 and v2.0 that transforms Gift from a single-workstation 1M-LOC toolchain into a **self-hosting, cryptographically auditable, 10M-LOC enterprise monorepo platform**—without altering a single frozen Class A language rule.

### 0.1 Constitutional Class A Preservation Boundary

Every mechanism specified in this document operates strictly behind frozen Class A interfaces:

| Frozen Class A Invariant | Track B9 Compliance Guarantee |
| :--- | :--- |
| **Syntax & Grammar (`30` keywords, `0` `@`, `169` EBNF)** | Zero syntax changes. All bootstrap, CAS, and monorepo knobs live exclusively in `gift.toml`, `gift.lock v2`, `gift.bootstrap.lock`, and CLI flags. |
| **Wall 2 TCB Hygiene (`{syn, sha2}`, $\le 16\text{ KB}$ stack)** | Zero new crates or LOC added to Wall 2. Remote CAS is treated as an untrusted Wall 1 oracle; downloaded `GFC1 v2` proofs are always re-checked locally by Wall 2. |
| **Cryptographic Separation Law (`HC-03` / `HC-09`)** | **SHA-256** exclusively for Wall 2 TCB, `GFI1 v2` header, `GFC1 v2`, `sysroot_sha256`, and bootstrap binary identity (`Stage2`/`Stage3`/`DDC`). **BLAKE3** exclusively outside Wall 2 (`api_hash`, `impl_hash`, `gift.lock v2`, `GFTSPAN2`, `GSP2`, and all `Remote Salsa + GFC1 CAS` artifact keys) with prefix-free domain tags `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`. |
| **Wire Naming Separation (`NC-04`)** | `GFTSPAN2` remains exclusively debug/span tables; `GSP2` remains exclusively `PersistedCps<S>` checkpoints. Build/proof blobs reuse Gift's canonical BLAKE3 `GFCAS2` object substrate while remote ActionCache RPCs use the distinct `GFBCAS2` protocol namespace. |
| **Zero Magic-Number Limits (Law 9)** | Every operational bound is partitioned into immutable **Class 1** mathematical/physical invariants vs. configurable **Class 2** `gift.toml` parameters (§4.1). |

### 0.2 Unified 3-Pillar Topology

```text
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ PILLAR 1: 3-STAGE SELF-HOSTING BOOTSTRAP & DIVERSE DOUBLE-COMPILING (DDC)  [Gift v2.0]  │
│                                                                                          │
│   Stage 0 (Rust) ──► Stage 1 (Gift) ──► Stage 2 (Gift) ──► Stage 3 (Gift)               │
│                                              │                  │                        │
│                                              └── SHA256 == SHA256 (Fixed-Point Invariant)│
│                                              │                                           │
│   gift-vm (GFVM1 Oracle) ──► Stage 1_DDC ──► Stage 2_DDC                                │
│                                              └── SHA256 == SHA256 (DDC Backdoor Proof)  │
└──────────────────────────────────────────────┬───────────────────────────────────────────┘
                                               │ ToolchainTarget_Hash = SHA256(Stage2_Bin)
                                               ▼
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ PILLAR 2: CONTENT-ADDRESSED DISTRIBUTED BUILD & PROOF CACHE (Remote Salsa + GFC1 CAS)   │
│                                                                                          │
│   Key = BLAKE3("GIFT:CAS:ACTION_KEY:V2\0" || AST_norm || GFI1v2_Deps || gift.lock_v2)   │
│                                                                                          │
│   [L1: In-Process Salsa RAM] ◄──► [L2: Local NVMe CAS] ◄──► [L3: Org Remote GFBCAS2]     │
│                                                                 │                        │
│       • Shares: GFI1 v2 stubs, GFIR1/objects, GFTSPAN2, AND Wall 2 GFC1 v2 proofs        │
│       • Zero-Trust Proof Ingestion: Remote GFC1 v2 ALWAYS re-verified by local Wall 2    │
└──────────────────────────────────────────────┬───────────────────────────────────────────┘
                                               │ Shallow Hydration (GFI1 v2 mmap + GFC1)
                                               ▼
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ PILLAR 3: 10M-LOC ENTERPRISE MONOREPO SCALING & SUB-200ms gift-lsp          [Gift v1.5]  │
│                                                                                          │
│   • 4-Hash Early Cutoff (api_hash / spec_hash / effect_hash / impl_hash isolation)       │
│   • Pipelined Parallel Module Scheduler (GFI1 v2 unblocks dependents before body codegen)│
│   • Sparse Focus-Set LSP (Active 50–500 modules in RAM; 49,500+ modules mmap'd GFI1 v2)  │
│   • Sub-200ms p99 Interactive SLO + Async Tier-2/3 SMT & Remote Proof Offload            │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

### 0.3 Master Invariant & Theorem Index

| ID | Formal Invariant / Guarantee | Pillar | Section |
| :--- | :--- | :--- | :--- |
| **`B9-INV-1`** | **Self-Hosting Fixed Point:** $\mathsf{SHA256}(\mathsf{Stage2\_Binary}) = \mathsf{SHA256}(\mathsf{Stage3\_Binary})$ across identical target triples and canonical source trees. | Pillar 1 | §1.2 |
| **`B9-INV-2`** | **Diverse Double-Compiling (DDC) Equivalence:** $\mathsf{SHA256}(\mathsf{Stage2\_Native}) = \mathsf{SHA256}(\mathsf{Stage2\_DDC})$ where $\mathsf{Stage2\_DDC}$ is bootstrapped through the independent `gift-vm` (`GFVM1`) interpreter. | Pillar 1 | §1.3 |
| **`B9-INV-3`** | **Wall 2 Dual-Kernel Parity:** For every verification condition $\mathrm{VC}$ and certificate $\pi$, $\mathsf{Wall2}_{\text{Rust}}(\mathrm{VC}, \pi) = \mathsf{Wall2}_{\text{Gift}}(\mathrm{VC}, \pi) \in \{\mathsf{Accept}, \mathsf{Reject}\}$. | Pillar 1 | §1.1 |
| **`B9-INV-4`** | **Zero-Trust CAS Proof Soundness:** A Byzantine or compromised L3 Remote CAS cannot induce acceptance of an unsound `GFC1 v2` proof; every fetched certificate passes local Wall 2 `{syn, sha2}` verification before marking a module `Proven`. | Pillar 2 | §2.2 |
| **`B9-INV-5`** | **Hermetic Action-Key Determinism:** Equal `ActionKey` digests imply semantically and bit-for-bit identical deterministic outputs (`GFI1 v2`, `GFIR1`, `.o`, `GFC1 v2`, diagnostics), independent of host path, clock, UID, or thread count. | Pillar 2 | §2.1 |
| **`B9-INV-6`** | **Body-Hash Early-Cutoff Isolation:** Any edit preserving a module's `(api_hash, spec_hash, effect_hash, layout_hash)` triggers zero downstream re-parsing, zero downstream re-typechecking, and zero downstream Wall 1/Wall 2 re-verification. | Pillar 3 | §3.2 |
| **`B9-INV-7`** | **Schedule-Invariant Parallelism:** Output artifacts and diagnostic orderings are strictly invariant over worker thread count $P \in [1, P_{\max}]$ and work-stealing interleaving. | Pillar 3 | §3.3 |
| **`B9-INV-8`** | **Sparse LSP Memory Bound:** Resident set size of `gift-lsp` scales as $O(|\text{FocusSet}|_{\text{AST}} + |\text{Monorepo}|_{\text{GFI1\_mmap}})$, remaining strictly sub-linear in total monorepo LOC. | Pillar 3 | §3.4 |

---

## 1. Pillar 1 — 3-Stage Deterministic Self-Hosting Compiler Bootstrap & Diverse Double-Compiling (DDC)

### 1.1 Stage Architecture & Self-Hosting Compiler Subset

Gift v1.0 establishes a frozen, memory-safe Rust Stage 0 compiler (`giftc-stage0`). In Gift v2.0, the compiler frontend, middle-end, Salsa query engine, `GFIR1` optimizer, and code generators are written in Gift itself (`giftc-src`), while preserving the exact 5-tier IR pipeline (`L0-HIR` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `M0-ANF` $\to$ `GFIR1`) and emitting bit-exact `GFI1 v2` and `GFC1 v2` artifacts.

#### 1.1.1 Four-Stage Bootstrap Pipeline

| Stage | Compiler Binary Used | Source Compiled | Produced Artifact | Role & Trust Semantics |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 0** | `giftc-stage0` (Frozen Rust v1.x reference compiler) | `giftc-src` (Gift v2.0 compiler source) | `Stage1_Binary` | Untrusted seed bridge. May differ in codegen/optimization layout from Gift's own codegen. |
| **Stage 1** | `Stage1_Binary` (Gift compiled by Rust) | `giftc-src` (Identical Git commit) | `Stage2_Binary` | First self-compiled Gift compiler. Uses Gift's own optimizer, ABI layout, and codegen. |
| **Stage 2** | `Stage2_Binary` (Gift compiled by Stage 1) | `giftc-src` (Identical Git commit) | `Stage3_Binary` | Fixed-point witness. Must be bit-for-bit identical to `Stage2_Binary`. |
| **Stage 3 (Gate)** | Verification Comparator (`gift-bootstrap-audit`) | `Stage2_Binary` vs. `Stage3_Binary` | `gift.bootstrap.lock` | Asserts `SHA256(Stage2_Binary) == SHA256(Stage3_Binary)` (`B9-INV-1`). Release gate fails on 1-bit divergence. |

#### 1.1.2 Self-Hosting Language & Effect Discipline (`Gift-Bootstrap-Core`)

To guarantee hermetic determinism by construction, `giftc-src` is compiled under a strict effect ceiling enforced by Gift's own row-effect type system:

1. **Zero Ambient Non-Deterministic Effects:** Every compiler pass from `P0.0` (Lexer) through `P7` (Codegen) is typed as pure or restricted strictly to deterministic capability handles (`with StdFsReadOnly, StdAlloc`). Ambient `Clock`, `Rand`, `Net`, `EnvUnfiltered`, and `ProcessSpawn` effects are **statically forbidden** inside `giftc-src` core passes.
2. **Deterministic Collections Only:** Unseeded or randomized hash iteration is statically disallowed across compiler IRs. Every map/set emitted to IR, symbol tables, or wire formats uses canonical `BTreeMap` or `CanonTag`-sorted `BoundedMap` / `Vec` structures.
3. **Wall 2 TCB Independence (`B9-INV-3`):** The minimal Wall 2 proof kernel (`gift-verifier`, strictly `{syn, sha2}`) is **never absorbed into the self-hosting trust chain alone**. Even after Gift v2.0 self-hosts, release verification runs **Dual-Kernel Parity**: both the frozen Rust `{syn, sha2}` Wall 2 binary and the self-hosted Gift Wall 2 binary must agree bit-for-bit on the entire standard library and compiler verification corpus. Any disagreement halts the release pipeline immediately (`E-BOOT-WALL2-DRIFT`).

---

### 1.2 The Fixed-Point Determinism Invariant (`SHA256(Stage2_Binary) == SHA256(Stage3_Binary)`)

#### 1.2.1 Formal Fixed-Point Statement (`B9-INV-1`)

Let $\mathcal{C}(B, S, T)$ denote executing compiler binary $B$ on canonical source tree $S$ targeting triple $T$ inside the hermetic bootstrap sandbox $\mathcal{H}$. Define:

$$B_1 = \mathcal{C}(B_0, S, T), \qquad B_2 = \mathcal{C}(B_1, S, T), \qquad B_3 = \mathcal{C}(B_2, S, T)$$

The bootstrap succeeds if and only if:

$$\mathsf{SHA256}(B_2) = \mathsf{SHA256}(B_3)$$

Note why $B_1$ is **not** required to equal $B_2$: $B_0$ (Rust Stage 0) and $B_1$ (Gift Stage 1) may use different register allocators, inlining heuristics, or runtime standard library layouts. However, if $B_1$ faithfully implements the Gift v2.0 compiler semantics, then $B_2$ is produced by Gift's own semantics, and $B_3$ is produced by running $B_2$ on the exact same source $S$. Any divergence $\mathsf{SHA256}(B_2) \neq \mathsf{SHA256}(B_3)$ proves either (a) a non-determinism bug in `giftc-src`, (b) a miscompilation in $B_0$ or $B_1$, or (c) an asymmetric Trojan payload.

#### 1.2.2 Eight-Point Hermetic Bit-Exactness Elimination Matrix

Achieving bit-for-bit binary identity across Stage 2 and Stage 3 requires eliminating all eight classical sources of compiler non-determinism:

| # | Non-Determinism Vector | Mandatory Gift v2.0 Mitigation |
| :--- | :--- | :--- |
| **1** | **Timestamps & Wall Clock** | `SOURCE_DATE_EPOCH=0` enforced; zero `__DATE__`/`__TIME__` equivalents; archive (`ar`) headers zeroed (`mtime=0, uid=0, gid=0, mode=0644`); PE/COFF timestamps zeroed. |
| **2** | **Filesystem Paths & Working Directories** | Virtualized canonical mount root `/gift-src/` and `/gift-out/` remapped at `P0.0` VFS ingestion; zero absolute host paths in `GFTSPAN2`, DWARF, panic messages, or `GFI1 v2`. |
| **3** | **Hash-Table Iteration Order** | All IR symbol tables, monomorphization queues, and `GFI1 v2` export tables sorted lexicographically by canonical `CanonTag` / `DefPath` before serialization or codegen. |
| **4** | **Parallel Thread Scheduling** | Parallel workers emit per-module buffers indexed by deterministic topological `ModuleId`; final merge/link step concatenates strictly in ascending `(PkgId, ModuleId, DefId)` order. |
| **5** | **Pointer-Address Sorting & Arena IDs** | Zero pointer-to-integer casts (`uintptr_t`) in sort keys or hash inputs; all arena indices are assigned deterministically per-module in DFS AST order. |
| **6** | **Linker & Binary Metadata** | Deterministic linker flags (`--build-id=none` or content-derived SHA-256 build-id, `-Wl,--sort-section=name`, macOS `-no_uuid` / content-derived `LC_UUID`, zeroed Mach-O/ELF padding bytes). |
| **7** | **Floating-Point Constant Folding** | All compile-time float ops use Gift's `TotalF64` (IEEE-754 totalOrder canonical NaN `0x7ff8_0000_0000_0000`, roundTiesToEven) and exact `Decimal<S>` / `I256` software arithmetic—zero host FPU rounding-mode leakage. |
| **8** | **External Sysroot & Linker Drift** | Pinned `sysroot_sha256` and hermetic linker digest recorded in `gift.bootstrap.lock`; zero host `/usr/lib` or ambient `LD_LIBRARY_PATH` resolution. |

#### 1.2.3 Divergence Localization (`gift-bootstrap-audit`)

If `SHA256(Stage2_Binary) != SHA256(Stage3_Binary)`, the bootstrap driver does not merely print two hashes; it runs a 3-level differential bisection:
1. **IR Boundary Check:** Compare `BLAKE3(L0-HIR)`, `BLAKE3(L1-MemIR)`, and `BLAKE3(GFIR1)` per module between Stage 2 and Stage 3 to isolate whether divergence occurred in the frontend, optimizer, or backend/linker.
2. **Object Section Diff:** Compare normalized ELF/Mach-O/PE section digests (`.text`, `.rodata`, `.data`, `.symtab`, `GFTSPAN2`) per object file.
3. **Diagnostic Emission:** Emit `E-BOOT-FIXEDPOINT-DIVERGENCE` naming the exact `(ModuleId, PassName, SectionName, FirstDifferingOffset)`.

---

### 1.3 Diverse Double-Compiling (DDC) via Independent `gift-vm` (`GFVM1`) Interpreter Bootstrap

A fixed-point check (`SHA256(Stage2) == SHA256(Stage3)`) catches non-determinism and accidental miscompilation, but **cannot by itself defeat a self-reproducing *Trusting Trust* compiler backdoor** (Thompson, 1984): a malicious Stage 0 binary can inject a backdoor into Stage 1 that recognizes `giftc-src` and faithfully re-injects the exact same backdoor into Stage 2 and Stage 3, satisfying `SHA256(Stage2) == SHA256(Stage3)` while remaining compromised!

Gift v2.0 defeats *Trusting Trust* using **David A. Wheeler's Diverse Double-Compiling (DDC)**, leveraging Gift's existing **Path C `gift-vm` (`GFVM1`)** independent register bytecode VM (Doc 53) as the trusted diverse compiler-execution oracle.

#### 1.3.1 Dual-Path DDC Architecture

```text
                       ┌──────────────────────────────────────┐
                       │ Audited Source Tree: giftc-src (S)   │
                       └──────────┬────────────────┬──────────┘
                                  │                │
         ┌────────────────────────▼──────┐  ┌──────▼───────────────────────────┐
         │ PATH A: Native Bootstrap      │  │ PATH B: Diverse GFVM1 Oracle     │
         │ (Untrusted Candidate Chain)   │  │ (Independent Trusted Path)       │
         ├───────────────────────────────┤  ├──────────────────────────────────┤
         │ 1. B_0 (Rust Stage 0 / Dist)  │  │ 1. Audit tiny GFVM1 interpreter  │
         │    compiles S ──► B_1_native  │  │    (Path C: #![forbid(unsafe)]   │
         │                               │  │     or independent C23/Wasm VM)  │
         │ 2. B_1_native compiles S      │  │ 2. Compile S to GFVM1 bytecode   │
         │    ──► B_2_native             │  │    via minimal audited emitter   │
         │                               │  │    ──► giftc.gfvm1               │
         │                               │  │ 3. Execute giftc.gfvm1 on        │
         │                               │  │    GFVM1 VM with input S         │
         │                               │  │    ──► B_1_ddc (Native binary)   │
         │                               │  │ 4. Execute B_1_ddc on input S    │
         │                               │  │    ──► B_2_ddc (Native binary)   │
         └────────────────────────┬──────┘  └──────┬───────────────────────────┘
                                  │                │
                                  ▼                ▼
                   ┌──────────────────────────────────────────────┐
                   │ DDC EQUIVALENCE GATE (B9-INV-2)              │
                   │                                              │
                   │   SHA256(B_2_native) == SHA256(B_2_ddc)      │
                   │                                              │
                   │   AND: SHA256(B_2_native) == SHA256(B_3)     │
                   └──────────────────────────────────────────────┘
```

#### 1.3.2 Why `GFVM1` DDC Closes the *Trusting Trust* Attack Surface

1. **Architectural & Toolchain Diversity:** Path A relies on a complex native optimizing compiler (`rustc`/LLVM or a prebuilt Gift binary). Path B executes `giftc-src` inside the small, `#![forbid(unsafe_code)]`, 16-byte-instruction `GFVM1` register interpreter (and optionally a second independent C23 or Wasm `GFVM1` interpreter built with GCC/Clang). Because `GFVM1` has zero native machine-code emitter and zero LLVM dependency, a Trojan in `rustc`/LLVM or a prebuilt `giftc` binary cannot correlate or survive across the bytecode VM boundary.
2. **Proof Sketch of DDC Soundness (`B9-INV-2`):**
   - Suppose $S$ (`giftc-src`) is audited and clean (contains no backdoor).
   - Suppose Path B (`GFVM1` interpreter + minimal audited bytecode translator) is independent of Path A and contains no coordinated backdoor targeting `giftc-src`.
   - Then `B_1_ddc` is a faithful native compilation of $S$, and `B_2_ddc` is the faithful output of `B_1_ddc` compiling $S$.
   - If `B_2_native` contained a backdoor injected by `B_0`, then `B_2_native` would differ from the clean `B_2_ddc`, violating `SHA256(B_2_native) == SHA256(B_2_ddc)`.
   - Conversely, if `SHA256(B_2_native) == SHA256(B_2_ddc)` holds, then **every bit** of `B_2_native` is proven to correspond strictly to the audited source $S$—eliminating the need to trust `B_0`!
3. **3-Way Backend Differential Verification:** In addition to native-vs-`GFVM1` DDC, Gift's release gate cross-checks `GFIR1` semantic equivalence across LLVM, Cranelift, and C23 backends (per Law #4, Doc 08), ensuring that backend miscompilations in any single native code generator are detected before binary publication.

#### 1.3.3 Operational Cadence & Performance Budgeting

Executing a full compiler self-compilation inside an interpreter (`GFVM1`) is roughly $15\times$–$40\times$ slower than native execution. Gift manages this cleanly via tiered CI cadence:
- **Per-PR CI Gate:** Native Stage 0 $\to$ Stage 1 $\to$ Stage 2 $\to$ Stage 3 fixed-point check (`B9-INV-1`), accelerated by L3 Remote CAS for unchanged compiler modules (`<4 min` wall-clock).
- **Nightly & Release-Candidate Gate:** Full `GFVM1` DDC bootstrap (`B9-INV-2`) + Dual-Kernel Wall 2 Parity (`B9-INV-3`) across all Tier-1 target triples (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`).
- **Fuel-Metered Checkpointing:** `GFVM1` executes per-module compilation units independently with deterministic fuel budgets (`[limits.bootstrap.gfvm1_module_fuel]`), enabling parallel distribution of `Stage1_DDC` module compilations across CI workers while preserving bit-exact link order.

---

### 1.4 Signed Bootstrap Provenance (`gift.bootstrap.lock` & SLSA L4)

Every official Gift v2.0 compiler release publishes a signed, in-toto / SLSA Level 4 provenance manifest (`gift.bootstrap.lock`) containing:
- `source_git_tree_sha256`: Canonical Git tree digest of `giftc-src`.
- `stage0_compiler_sha256`: Digest of the Rust Stage 0 seed binary.
- `gfvm1_oracle_sha256`: Digest of the independent `GFVM1` interpreter binary.
- `stage2_native_sha256`, `stage3_native_sha256`, `stage2_ddc_sha256`: All three **must be identical**.
- `wall2_rust_sha256` & `wall2_gift_sha256`: Dual-kernel parity digests.
- `sigstore_rekor_bundle`: Transparency-log inclusion proof and multi-party maintainer threshold signatures ($t$-of-$n$ quorum).

---

## 2. Pillar 2 — Content-Addressed Distributed Build & Proof Cache (`Remote Salsa + GFC1 CAS`)

In an organization with 1,000+ engineers and 10M LOC, recompiling unchanged transitive modules and re-running Wall 1 SMT solvers (`Z3`/`cvc5`/`Spacer`) on every laptop and CI runner wastes 95%+ of compute. Gift v1.5/v2.0 extends the local Salsa 2022 query engine into a **hermetic, content-addressed distributed build and proof cache (`Remote Salsa + GFC1 CAS`)**.

### 2.1 Hermetic Artifact Graph & Canonical Key Derivation

Every cacheable compilation and verification unit in Gift is addressed by a **pure, prefix-free BLAKE3 Action Key** (strictly honoring `HC-03`/`HC-09` cryptographic separation—BLAKE3 outside Wall 2, SHA-256 inside Wall 2):

$$\mathsf{ActionKey}(M, k) = \mathsf{BLAKE3}\Big(\texttt{"GIFT:CAS:ACTION\_KEY:V2\textbackslash0"} \;\|\; H_{\text{ast}}(M) \;\|\; H_{\text{gfi1}}(\text{Deps}(M)) \;\|\; H_{\text{lock}} \;\|\; H_{\text{tc}}(T) \;\|\; \mathsf{Tag}(k)\Big)$$

#### 2.1.1 Component-by-Component Key Anatomy

| Input Field | Domain Tag / Derivation | Why It Maximizes Hit Rate Without Breaking Soundness |
| :--- | :--- | :--- |
| **`H_ast(M)`** (`normalized AST`) | `BLAKE3("GIFT:CAS:AST_NORM:V2\0" \|\| CanonHIR(M))` | Strips whitespace, comments, `TriviaMap` doc comments, and byte-offset spans; alpha-normalizes local binder spans. Formatting edits, comment updates, and line-number shifts achieve **100% cache hits** on compiled objects and `GFC1 v2` proofs! |
| **`H_gfi1(Deps(M))`** (`GFI1 v2` interface Merkle root) | `BLAKE3("GIFT:CAS:GFI1_DEPS:V2\0" \|\| Sorted[(DepName, api_hash, spec_hash, effect_hash, layout_hash)])` | Captures **only** the public interface, `spec` contracts, effect rows, and `Zone A` ABI layouts of direct dependencies—**strictly excluding `impl_hash`**. Editing a dependency's function body never invalidates `M`'s ActionKey! |
| **`H_lock`** (`gift.lock v2`) | `BLAKE3("GIFT:CAS:LOCK_V2:V2\0" \|\| CanonLockSlice(M))` | Scoped to `M`'s transitive package-graph slice (exact versions, effect-budget ceilings, feature flags, `sysroot_sha256`). Unrelated packages added to the monorepo root lockfile do not bust `M`'s cache. |
| **`H_tc(T)`** (`ToolchainTarget`) | `BLAKE3("GIFT:CAS:TOOLCHAIN:V2\0" \|\| SHA256(Stage2_Binary) \|\| TargetTriple \|\| OptProfile \|\| DeterminismFlags)` | Binds the exact verified compiler binary and target ABI. Zero host environment variables, zero `cwd`, zero user UIDs. |
| **`Tag(k)`** (`ArtifactKind`) | 1-byte canonical enum: `0x01=GFI1v2`, `0x02=GFIR1`, `0x03=OBJ`, `0x04=GFC1v2_PROOF`, `0x05=GFTSPAN2`, `0x06=DST_SUMMARY` | Separates distinct artifact families cleanly while sharing the identical input digest graph. |

> **Span-Table Separation (`GFTSPAN2`):** Because `H_ast(M)` strips source spans to preserve cache hits across whitespace/comment edits, debug symbols and diagnostic spans are cached separately under `GIFT:CAS:GFTSPAN2:V2\0` keyed by `(raw_file_blake3, H_tc)`. Compiled `.o` machine code and `GFC1 v2` proofs remain 100% invariant under formatting changes.

---

### 2.2 Dual-Artifact Sharing: Compiled Objects AND Wall 2 Verified `GFC1 v2` Proofs

Gift's CAS uniquely caches **two fundamentally different trust classes** of artifacts in one unified graph:

| Artifact Class | Examples | Production Cost | Trust Model on L3 CAS Hit | Verification Cost on Hit |
| :--- | :--- | :--- | :--- | :--- |
| **Class I: Proof-Carrying Certificates** | `GFC1 v2` Wall 2 proofs (`0x04`) | High (`50ms–30s` Wall 1 SMT/CEGIS search) | **Zero-Trust (`B9-INV-4`):** Remote CAS is treated as an untrusted Wall 1 adversary. | **Local Wall 2 `{syn, sha2}` linear-time check (`<2ms`, $\le 16\text{ KB}$ stack).** |
| **Class II: Compiled Code & Interfaces** | `GFI1 v2` (`0x01`), `GFIR1` (`0x02`), `.o` / `.rlib` (`0x03`), `GFTSPAN2` (`0x05`) | Medium (`10ms–2s` typecheck + codegen) | **Attested / Policy-Gated:** Verified via Org KMS/Sigstore CI builder signature (default) or local re-compilation in `--cas-verify-mode=paranoid`. | Ed25519/Sigstore signature check (`<0.2ms`) + BLAKE3 blob integrity check. |

#### 2.2.1 The Zero-Trust Proof Ingestion Protocol (`B9-INV-4`)

When a developer laptop or CI runner requests verification for module $M$:
1. **Local VC Extraction:** The local compiler lowers $M$ to `M0-ANF` and computes the canonical verification condition $\mathrm{VC}(M)$ and its Wall 2 cryptographic binding digest $\mathsf{SHA256}(\text{VC\_Frame}(M))$.
2. **CAS Lookup:** Compute `ProofKey = ActionKey(M, 0x04)` and query L2 Local NVMe $\to$ L3 Remote CAS.
3. **Local Wall 2 Check (Mandatory):** On a CAS hit returning blob $\pi \in \{0,1\}^*$, the client **never** trusts a cached `"verified=true"` boolean flag. Instead, it feeds $(\mathrm{VC}(M), \pi)$ directly into the local Wall 2 `{syn, sha2}` kernel:
   - If $\mathsf{Wall2.verify}(\mathrm{VC}(M), \pi) = \mathsf{Accept}$: Module $M$ is promoted to `Evidence::Proven`. Zero SMT solver invocation required!
   - If $\mathsf{Wall2.verify}(\mathrm{VC}(M), \pi) = \mathsf{Reject}$: The client emits warning `W-CAS-PROOF-REJECTED`, quarantines the remote digest, logs a security telemetry alert to the org CAS auditor, and transparently falls back to local Wall 1 solving.

**Consequence:** Even a **completely compromised or Byzantine L3 Remote CAS** can never cause Gift to accept an invalid proof. It can only degrade performance (by forcing local Wall 1 re-solving), never soundness!

---

### 2.3 Three-Tier Remote Salsa Architecture & Shallow Hydration

Salsa 2022's memoization layer is extended into a **3-Tier Hierarchical Cache** without altering Salsa's pure query semantics:

```text
  ┌─────────────────────────────────────────────────────────────────────┐
  │ L1: In-Process Salsa 2022 Memo Tables (RAM, sub-microsecond)        │
  │     • Active Focus Set AST/HIR, typecheck results, local VCs        │
  └───────────────────────────────┬─────────────────────────────────────┘
                                  │ L1 Miss
  ┌───────────────────────────────▼─────────────────────────────────────┐
  │ L2: Local Workstation NVMe CAS (~/.cache/gift/cas-v2, 0.1–1ms)      │
  │     • Content-addressed blob store + LMDB ActionCache index         │
  │     • Survives branch switches (`git checkout`), editor restarts    │
  └───────────────────────────────┬─────────────────────────────────────┘
                                  │ L2 Miss
  ┌───────────────────────────────▼─────────────────────────────────────┐
  │ L3: Org Remote CAS (`GFBCAS2` over `GFCAS2` / HTTP/3 / gRPC, 5–40ms)            │
  │     • Shared across all CI runners + developer laptops              │
  │     • Read-Write for Attested CI Builders; Read-Only for Laptops    │
  │     • Optional Bazel/Buck2 REAPI v2 Wire Compatibility Bridge       │
  └─────────────────────────────────────────────────────────────────────┘
```

#### 2.3.1 Shallow Hydration ("Build-Without-the-Bytes")
At 10M-LOC scale, eagerly downloading every transitive `.o` object file to a developer laptop would saturate network bandwidth and disk I/O. Gift implements **Lazy / Shallow Hydration**:
1. During `gift check`, `gift verify`, and `gift-lsp` sessions, the client hydrates **only** `GFI1 v2` interface stubs (typically `4–24 KB` compressed per module) and `GFC1 v2` proof blobs (for locally verified modules).
2. Compiled `.o` object files remain **digest-only handles** (`RemoteBlobRef { blake3, size }`) in L2 until an explicit `gift build` or `gift test` link step actually requires the bytes—or, when using Remote Execution (RBE), the linker runs remotely against L3 CAS directly and streams back only the final binary or test result.

#### 2.3.2 Write-Isolation, Security & Eviction Policy
- **Asymmetric Write Privileges (Poisoning Defense):** Developer laptops operate with **Read-Only** credentials to the shared org L3 CAS by default (`--cas-mode=ro`). Only hermetic, attesting CI builders hold **Read-Write** tokens to populate the shared L3 ActionCache. Developers may optionally use an isolated personal/branch overlay namespace (`org/dev/<user>`) that never pollutes main-branch CI.
- **Zero Negative Caching:** Failed builds, type errors, and Wall 1 SMT timeouts are **never** written to L3 CAS, preventing transient solver timeouts or flakiness from poisoning other engineers.
- **Compression & Framing:** All `GFI1 v2`, `GFIR1`, and `GFC1 v2` blobs are compressed using pre-trained `zstd` dictionaries keyed by `ToolchainTarget` (`~4.5x` compression ratio on `GFI1 v2` and `GFC1 v2`), with FastCDC content-defined chunking for blobs exceeding `4 MiB`.
- **GC & Retention:** L3 CAS uses dual-tier retention: pinned GC roots for active release branches and recent main-branch commits (last $N$ green commits), plus LRU/LFU eviction for ephemeral feature-branch blobs.

---

### 2.4 Wire Protocol (`GFBCAS2` over `GFCAS2`) & REAPI v2 Interoperability

To fit seamlessly into existing Google/Meta/enterprise build fleets (Bazel, Buck2, Buildbarn, BuildGrid, NativeLink), `GFBCAS2` (layered atop Gift's canonical `GFCAS2` BLAKE3 blob store) defines a clean dual-protocol contract:
1. **Native `GFBCAS2` gRPC / HTTP/3 API:**
   - `BatchGetActionResults(keys: [ActionKey]) -> [Option<SignedActionResult>]` (single round-trip pipeline prefetch for entire dependency cones).
   - `FindMissingBlobs(digests: [Blake3Digest]) -> [Blake3Digest]` (deduplicated upload negotiation).
   - `StreamReadBlob(digest, offset, limit)` / `StreamWriteBlob(digest, zstd_chunks)`.
   - `GetProofCertificate(vc_sha256, action_key) -> GFC1v2Blob` (fast-path lookup indexed by both `ActionKey` and canonical `VC_SHA256`, allowing proof reuse even across refactored modules that produce the exact same mathematical VC!).
2. **REAPI v2 Adapter Bridge:** Maps `ActionKey` $\leftrightarrow$ REAPI `Digest` (using BLAKE3 digest function `DIGEST_FUNCTION_BLAKE3`), enabling organizations to run Gift's distributed cache directly atop existing Buildbarn / NativeLink / EngFlow clusters with zero custom server maintenance.

---

## 3. Pillar 3 — 10M-LOC Enterprise Monorepo Scaling & Sub-200ms `gift-lsp`

### 3.1 Target Scale Envelope & Quantitative SLOs

Gift v1.5/v2.0 is architected specifically for Google/Meta-class enterprise monorepos:

| Dimension / Metric | Target Enterprise Envelope | Latency / Resource SLO (Class 2 Tunable) |
| :--- | :--- | :--- |
| **Monorepo Size** | `10,000,000+` LOC · `50,000` modules · `5,000` packages | Supported natively in a single `gift.toml` workspace |
| **Active Developer Focus Set** | `50–500` open/edited modules (~`100k` LOC) | Full `L0-HIR` / Salsa L1 RAM residency |
| **CI Cold Build (L3 CAS Warm, 10-file PR)** | Full typecheck + Wall 2 verify + link + test | **`< 15 s` p95** (via early-cutoff + shallow hydration) |
| **Local Edit $\to$ Diagnostic (`gift-lsp` Tier A/B)** | Single-function body edit | **`< 50 ms` p50 · `< 150 ms` p95** |
| **Interactive Completion / Hover / Goto-Def** | Any symbol across 10M LOC | **`< 40 ms` p50 · `< 200 ms` p99** |
| **Workspace-Wide Find-All-References** | Across all `50,000` modules | **`< 120 ms` p95** (via `gift-indexd` reverse index) |
| **`gift-lsp` Laptop Memory Ceiling** | 10M-LOC monorepo mounted | **`<= 1.5 GB` RSS** (`~400 MB` `mmap` `GFI1 v2` + `<= 1.1 GB` Focus Set) |

---

### 3.2 Early-Cutoff Salsa 2022 Interface Hashing (`GFI1 v2` Body-Hash Isolation)

At 10M-LOC scale, the single greatest enemy of incremental speed is **cascading invalidation**: editing a single private helper inside a foundational utility package must never trigger re-checking of 40,000 downstream modules.

#### 3.2.1 Five-Digest `GFI1 v2` Isolation Structure

Extending Doc 48's 4-hash model with explicit `Zone A` layout isolation, every module's `GFI1 v2` binary stub exports five orthogonal BLAKE3 digests:

| Digest Field | Contents Hashed | Downstream Consumers Invalidated When Changed |
| :--- | :--- | :--- |
| **`api_hash`** | Public/workspace-visible item names, signatures, generic bounds, `CanonTag`s, visibility tiers. | Direct dependents importing modified symbols (refined by Per-Item Digest below). |
| **`spec_hash`** | Public `spec` pre/post-conditions, invariants, and exported `Evidence` lattice tags (`Proven`/`Dst`/`Trust`). | Direct dependents whose Wall 1/Wall 2 proofs invoke this module's `spec` contracts. |
| **`effect_hash`** | Canonical ACI-normalized `! E1 \| E2` error rows and `with Eff` capability rows of exported functions. | Direct callers checking effect exhaustiveness and `gift.lock v2` effect budgets. |
| **`layout_hash`** | Exact field offsets, niche tags, alignment, and `Zone A` stack bounds of exported `struct`/`enum` types. | Downstream codegen (`L1-MemIR` / `GFIR1`), **not** downstream typechecking if `api_hash` is unchanged. |
| **`impl_hash`** | Function bodies, private helpers, local variable names, internal proof hints. | **ZERO downstream modules.** Only the edited module itself re-verifies and re-compiles! |

#### 3.2.2 Per-Item Export Digest (Fine-Grained Early Cutoff)

In a 10M-LOC monorepo, "barrel" or core utility modules (`std_org.money`, `std_org.auth`) are imported by tens of thousands of files. If Engineer A adds a new public function `pub fn format_eur(...)` to `std_org.money`, a module-level `api_hash` change would invalidate all 20,000 importers.

Gift v1.5 eliminates this via **Per-Item Export Digests** inside `GFI1 v2`:
1. `GFI1 v2` stores a sorted table of `(SymbolId, item_api_hash, item_spec_hash, item_effect_hash)` alongside the module-level `export_name_set_hash`.
2. When downstream module $N$ imports only `{Money, add_money}` from `std_org.money`, Salsa records tracked dependencies **only** on `(Money, add_money)` plus a negative-name-collision check (ensuring no newly added symbol shadows a glob import—and Gift's `P1.0` discourages/flags ambiguous glob imports).
3. **Theorem `B9-INV-6` (Fine-Grained Early Cutoff):** Adding a new non-colliding `pub` item or modifying an unreferenced `pub` item in `std_org.money` causes **zero** downstream invalidations in modules that do not reference that symbol.

#### 3.2.3 Salsa 2022 Durability Partitioning

| Durability Level | Workspace Entities | Salsa Validation Cost on Keystroke |
| :--- | :--- | :--- |
| **`Durability::HIGH`** | `std.*` (`PkgId(0)`), pinned third-party `GFI1 v2` stubs in `gift.lock v2`. | $O(1)$ global revision integer check (`0 ns` per-module traversal). |
| **`Durability::MEDIUM`** | All ~49,500 monorepo internal modules outside the developer's active Focus Set (mounted via read-only `GFI1 v2` `mmap`). | Checked only on `git pull` / `git checkout` / VFS bulk-sync events. |
| **`Durability::LOW`** | Active Focus Set (`50–500` locally edited or open modules). | Validated per-keystroke via incremental Salsa green-node verification. |

---

### 3.3 Parallel Per-Module Typecheck, Verification & Codegen Scheduler

Batch compilers serialize package A's codegen before starting package B's typecheck, starving multi-core CPUs on deep dependency chains. Gift v1.5/v2.0 uses a **Pipelined Work-Stealing Module Interface Graph (MIG) Scheduler**.

#### 3.3.1 Pipelined 3-Wave Concurrency Model

```text
  Module A:  [Parse + Skeleton] ─► [GFI1 v2 Emit] ──┬─► [Body Check + Wall 1/2 Verify] ─► [Codegen .o]
                                                    │ (Unblocks immediately!)
  Module B (depends on A):                          └─► [Parse + Skeleton] ─► [GFI1 v2 Emit] ─► [Body Check + Verify]
                                                                                     │
  Module C (depends on B):                                                           └─► [Parse + Skeleton] ─► ...
```

1. **Wave 1 — Parallel Parse & Interface Extraction (`P0.0–P1.5`):** All dirty modules in the build graph parse and compute their `GFI1 v2` public signatures in parallel across all available cores. Because Gift enforces explicit return/effect annotations on public functions (no cross-module Hindley-Milner whole-program inference), `GFI1 v2` extraction requires **zero** body typechecking!
2. **Wave 2 — Pipelined Body Typecheck & Dual-Wall Verification (`P2–P4`):** As soon as a module's direct dependencies have published their `GFI1 v2` stubs, the module enters the work-stealing verification queue **immediately**, running concurrently with its dependencies' own body verification and native codegen.
3. **Wave 3 — Speculative Remote Verification Offload (Straggler Mitigation):**
   - Each module's `M0-ANF` VC carries a static complexity score (derived from `BoundedFold` depth, nonlinear `Decimal`/`I256` constraints, and historical L3 solve-time metadata).
   - Fast modules (Tier-1 in-process solver, predicted `< 50 ms`) execute locally on workstation/CI threads.
   - Heavy modules (Tier-2/3 `Z3`/`cvc5`/`Spacer`, predicted `> 200 ms`) are speculatively dispatched to the Remote Build/Verify Execution pool (RBE) if enabled, returning a `GFC1 v2` certificate that is verified locally by Wall 2 in `< 2 ms`.

#### 3.3.2 Deterministic Scheduling Guarantee (`B9-INV-7`)

Despite aggressive work-stealing and speculative remote offload:
- Every worker thread operates on an immutable Salsa snapshot and writes exclusively to its own `ModuleId`-owned output slot.
- Diagnostics are collected into per-module vectors and merged strictly by `(PkgId, ModuleId, SpanStart, DiagCode)`.
- Linker inputs are ordered strictly by topological `(PkgId, ModuleId)`.
- Result: Running `gift build -j 1`, `gift build -j 16`, or `gift build -j 128 --remote-exec` produces **bit-for-bit identical** artifacts and byte-identical diagnostic streams.

---

### 3.4 Sub-200ms `gift-lsp` Architecture at 10M-LOC Scale

Traditional LSP servers choke above 500k–1M LOC because they parse the entire repository into in-memory ASTs, consuming 16–64 GB of RAM and stalling on every edit. `gift-lsp` v1.5 achieves **sub-200ms p99 responsiveness at 10M LOC within `<= 1.5 GB` RAM** through four cooperating mechanisms:

#### 3.4.1 Sparse Workspace Virtualization (Focus Sets + `mmap` `GFI1 v2`)
- **Explicit & Auto-Inferred Focus Sets:** The developer's active Focus Set consists of (a) packages listed in `gift.focus.toml` (or VCS sparse-checkout cone), (b) packages containing currently open editor tabs, and (c) packages with uncommitted local `git` modifications.
- **Zero-Parse Cold Mounting:** The remaining ~49,500 monorepo modules are **never parsed** by `gift-lsp`. Instead, `gift-lsp` hydrates their pre-built `GFI1 v2` binary stubs from L2/L3 CAS into a contiguous, zero-copy `mmap`'d read-only arena (`~8 KB` average per module $\approx 400\text{ MB}$ for 50,000 modules).
- **On-Demand Promotion:** Clicking "Go to Definition" into a cold module resolves the target `(FilePath, ByteOffset)` directly from the `mmap`'d `GFI1 v2` + `GFTSPAN2` index in `< 10 ms`. Only if the user edits that file is its package lazily promoted into the Focus Set.

#### 3.4.2 Cancellation-First Salsa Snapshots
- `gift-lsp` maintains one mutable coordinator thread (handling VFS edits and Salsa revision bumps) and a pool of read-only snapshot worker threads.
- Every keystroke increments the Salsa revision and sets an atomic cancellation flag on all in-flight background workers.
- Every Salsa query checks the cancellation token at loop/pass boundaries, unwinding stale work in **`< 5 ms`** so foreground interactive requests (`textDocument/completion`, `textDocument/hover`, `textDocument/definition`) never queue behind stale typechecks.

#### 3.4.3 Three-Tier Progressive Diagnostic Pipeline

| Tier | Trigger & Latency Budget | Passes Executed | User-Visible Feedback |
| :--- | :--- | :--- | :--- |
| **Tier A (Instant)** | Every keystroke (`< 20 ms` p95) | `P0.0` Lex/Parse + `P1.0` Local Name Res + Active Function Typecheck | Syntax errors, missing imports, local type/effect mismatches, autocomplete. |
| **Tier B (Interactive)** | Idle `50 ms` debounce (`< 150 ms` p95) | Full module typecheck against `mmap` `GFI1 v2` + L2/L3 `GFC1 v2` proof lookup + Local Wall 2 check + Tier-1 fast solver (`<= 50 ms` budget) | Cross-module errors, causal effect/capability diagnostics, green checkmarks for cached/Tier-1 `Proven` specs. |
| **Tier C (Background)** | On file save or `500 ms` idle (Async, non-blocking) | Deep Tier-2/3 SMT (`Z3`/`cvc5`/`Spacer`) or Remote RBE proof synthesis + Local Wall 2 verification | Complex invariant proofs, counterexample traces (`GFTREC01`), published asynchronously via `textDocument/publishDiagnostics`. |

#### 3.4.4 Global Reverse-Index Service (`gift-indexd`)
Operations that inherently span all 10M LOC—`Find All References`, `Call Hierarchy`, and `Workspace Symbol Search`—cannot scan 49,500 cold modules on the laptop. Instead:
- CI continuously builds and publishes a compact, immutable **Global Reverse-Index (`GFI-IDX2`)** containing trigram symbol tables and `DefId -> [CallerModuleId, Span]` inverted lists, synced incrementally as delta patches to L2/L3 CAS.
- `gift-lsp` answers workspace-wide queries by merging the immutable `GFI-IDX2` snapshot with live Salsa results from the active Focus Set—delivering exact 10M-LOC `Find All References` in **`< 120 ms` p95**.

---

## 4. Configuration Schema, Diagnostics & Adversarial Failure Modes

### 4.1 Class 1 (Immutable Laws) vs. Class 2 (`gift.toml` Configurable Parameters)

Strictly adhering to Constitutional Law 9 (Zero Arbitrary Magic Numbers):

| Category | Parameter / Invariant | Class | Default / Law |
| :--- | :--- | :--- | :--- |
| **Bootstrap** | `SHA256(Stage2) == SHA256(Stage3)` & `SHA256(Stage2) == SHA256(Stage2_DDC)` | **Class 1** | Immutable mathematical equality; never relaxable. |
| **Proof Soundness** | Mandatory local Wall 2 `{syn, sha2}` check on every L3 CAS `GFC1 v2` hit | **Class 1** | Immutable security law (`B9-INV-4`); cannot be disabled. |
| **Crypto Separation** | SHA-256 in Wall 2/Bootstrap; BLAKE3 in CAS/Salsa | **Class 1** | Immutable (`HC-03` / `HC-09`). |
| **Bootstrap** | `[bootstrap] gfvm1_module_fuel_limit` | **Class 2** | `10_000_000_000` fuel units per module (tunable for huge modules). |
| **CAS** | `[cache] remote_endpoint`, `mode` (`ro`/`rw`/`off`), `l2_max_bytes` | **Class 2** | `mode = "ro"`, `l2_max_bytes = "20GiB"`, `hydrate = "shallow"`. |
| **CAS** | `[cache] verify_objects_mode` (`signed`/`paranoid`) | **Class 2** | `"signed"` (Sigstore/Org KMS attestation required). |
| **Monorepo** | `[monorepo] remote_verify_threshold_ms`, `max_parallel_workers` | **Class 2** | `remote_verify_threshold_ms = 200`, `max_parallel_workers = "auto"`. |
| **LSP** | `[lsp] focus_set_max_modules`, `tier_b_debounce_ms`, `tier_1_solver_budget_ms`, `max_rss_mb` | **Class 2** | `500` modules, `50 ms`, `50 ms`, `1536 MiB`. |

### 4.2 Unified Diagnostic Codes (`gift.diag.v1` Class B Tooling Extension)

| Code | Severity | Subsystem | Trigger Condition & Actionable Remediation |
| :--- | :--- | :--- | :--- |
| **`E-BOOT-FIXEDPOINT-DIVERGENCE`** | Error | Bootstrap | `SHA256(Stage2_Binary) != SHA256(Stage3_Binary)`. Reports exact `(ModuleId, PassName, SectionName, Offset)`. |
| **`E-BOOT-DDC-MISMATCH`** | Error (Release Blocker) | Bootstrap DDC | `SHA256(Stage2_Native) != SHA256(Stage2_DDC)`. Halts release; flags potential miscompilation or supply-chain compromise. |
| **`E-BOOT-WALL2-DRIFT`** | Error (Release Blocker) | Dual-Kernel | Rust Wall 2 and Gift Wall 2 disagree on a `(VC, GFC1 v2)` pair. |
| **`W-CAS-PROOF-REJECTED`** | Warning + Security Alert | Remote CAS | Fetched `GFC1 v2` blob failed local Wall 2 `{syn, sha2}` verification; quarantined and re-solved locally. |
| **`E-CAS-SIGNATURE-INVALID`** | Error | Remote CAS | Fetched compiled object `.o`/`GFI1 v2` failed Org KMS/Sigstore signature verification; refused and rebuilt locally. |
| **`W-CAS-UNREACHABLE`** | Warning | Remote CAS | L3 Remote CAS offline/timed out; seamlessly degraded to L1/L2 local build + verification. |
| **`W-MONO-FOCUS-OVERFLOW`** | Warning | `gift-lsp` | Active Focus Set exceeded `[lsp] focus_set_max_modules`; LRU cold modules demoted back to `mmap` `GFI1 v2`. |

### 4.3 Adversarial Failure Mode & Graceful Degradation Matrix

| Threat / Failure Scenario | Detection Mechanism | System Behavior & Guarantee |
| :--- | :--- | :--- |
| **Compromised Stage 0 Binary (*Trusting Trust*)** | Nightly/Release `GFVM1` DDC Gate (`B9-INV-2`) | `E-BOOT-DDC-MISMATCH` blocks release; independent `GFVM1` oracle exposes Trojan divergence. |
| **Byzantine / Poisoned L3 CAS (Fake Proof)** | Local Wall 2 `{syn, sha2}` re-verification (`B9-INV-4`) | Proof rejected in `< 2 ms`; zero soundness loss; automatic fallback to local Wall 1 solving. |
| **Byzantine / Poisoned L3 CAS (Malicious `.o`)** | Org KMS/Sigstore attestation verification + BLAKE3 digest check | Blob rejected (`E-CAS-SIGNATURE-INVALID`); automatic fallback to local compilation. |
| **L3 CAS Network Outage / Air-Gapped Laptop** | Connection timeout (`[cache] connect_timeout_ms`) | Transparent fallback to L2 NVMe CAS + local Salsa (`W-CAS-UNREACHABLE`); zero workflow blockage. |
| **Monorepo Root `gift.toml` / Global Edit Storm** | Per-Item `GFI1 v2` Digest + `Durability::MEDIUM` | Only modules importing changed symbols or in the active Focus Set invalidate; cold modules stay `mmap`'d. |
| **Runaway Wall 1 SMT Query During Typing** | Cooperative Salsa cancellation + Tier B `50 ms` cap | Cancelled in `< 5 ms` on next keystroke; escalated asynchronously to Tier C / RBE without freezing editor. |

---

## 5. Phased Rollout Roadmap & 25-Point Constitutional Audit

### 5.1 Incremental Delivery Roadmap (Zero Big-Bang Risk)

| Phase | Target Release | Concrete Milestones & Exit Gates |
| :--- | :--- | :--- |
| **Phase 1: Local Determinism & `GFI1 v2` Per-Item Hashing** | **Gift v1.0 $\to$ v1.2** | Bit-exact Stage 0 builds (`SOURCE_DATE_EPOCH=0`, path remapping, deterministic linking); Per-Item Export Digests in `GFI1 v2`; L2 local NVMe CAS. |
| **Phase 2: `Remote Salsa + GFC1 CAS` & 10M-LOC Sparse LSP** | **Gift v1.5** | `GFBCAS2` (over `GFCAS2`) + REAPI v2 bridge; Zero-Trust `GFC1 v2` proof sharing; Shallow hydration; Focus-Set `mmap` `gift-lsp` + `gift-indexd` verified on synthetic 10M-LOC benchmark (`< 200 ms` p99). |
| **Phase 3: 3-Stage Self-Hosting & `GFVM1` DDC Gate** | **Gift v2.0** | `giftc-src` reaches 100% pass parity with Rust Stage 0; `SHA256(Stage2) == SHA256(Stage3)` green across all Tier-1 triples; full `GFVM1` DDC (`B9-INV-2`) + Dual-Kernel Wall 2 (`B9-INV-3`) + SLSA L4 `gift.bootstrap.lock` release gate. |

### 5.2 Proposed Track B9 ADR Locks (For M43 Ledger Consolidation)

- **`ADR-M43-B9-1` (3-Stage Self-Hosting + `GFVM1` DDC Release Gate):** Mandates bit-exact `SHA256(Stage2) == SHA256(Stage3)` on per-PR CI and independent `GFVM1` Diverse Double-Compiling (`SHA256(Stage2_Native) == SHA256(Stage2_DDC)`) plus Dual-Kernel Wall 2 parity on every Gift v2.0 release.
- **`ADR-M43-B9-2` (Zero-Trust `Remote Salsa + GFC1 CAS` Protocol):** Standardizes `GFBCAS2` (over `GFCAS2`) BLAKE3 domain-separated ActionKeys (`normalized AST + GFI1 v2 + gift.lock v2`), Read-Only laptop / Attested-CI-Write separation, shallow hydration, and non-bypassable local Wall 2 re-verification of every cached `GFC1 v2` proof.
- **`ADR-M43-B9-3` (10M-LOC Sparse `gift-lsp` & Per-Item `GFI1 v2` Early Cutoff):** Mandates Per-Item Export Digests, pipelined MIG parallel scheduling, `mmap`'d cold `GFI1 v2` arenas, cancellation-first Salsa snapshots, and `gift-indexd` reverse indexing to guarantee `< 200 ms` p99 IDE latency at 10M-LOC scale.

### 5.3 25-Point Supreme Audit Constitution Compliance Summary

| Constitutional Pillar | Audit Status | Evidence in This Spec |
| :--- | :--- | :--- |
| **Surface Purity (Laws 4, 6 — Zero `@`, 30 Keywords, 169 EBNF)** | **PASS** | `+0` keywords, `+0` `@` attributes, `+0` grammar productions; all config in `gift.toml` / lockfiles. |
| **Wall 2 TCB Hygiene (Law 12 — `{syn, sha2}`, Zero Expansion)** | **PASS** | `+0 LOC`, `+0` crates; remote CAS proofs always locally re-verified by Wall 2 (`B9-INV-4`); Dual-Kernel parity (`B9-INV-3`). |
| **Cryptographic & Wire Separation (`HC-03`, `HC-09`, `NC-04`)** | **PASS** | SHA-256 strictly in Wall 2/Bootstrap identity; BLAKE3 with `GIFT:CAS:*:V2\0` domain tags in CAS/Salsa; Build ActionCache `GFBCAS2` layered over canonical `GFCAS2`, strictly distinct from `GFTSPAN2`/`GSP2`. |
| **Zero Magic Numbers (Law 9 — Class 1 vs. Class 2)** | **PASS** | Complete Class 1 / Class 2 partition in §4.1. |
| **Determinism & Supply-Chain Integrity (Law 4 *Trusting Trust*)** | **PASS** | 8-point hermetic elimination (§1.2.2), `GFVM1` DDC (§1.3), SLSA L4 `gift.bootstrap.lock` (§1.4), schedule-invariant parallelism (`B9-INV-7`). |
| **Pure Design Discipline (Zero Implementation Code)** | **PASS** | Architecture, formal invariants, wire/key schemas, and operational contracts only; zero `.rs`/`.gift` implementation code. |
