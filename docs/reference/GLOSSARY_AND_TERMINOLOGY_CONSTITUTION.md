> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md)

# Gift Glossary & Terminology Constitution

> **Normative Status**: Single Authoritative Terminology Standard  
> **Scope**: Canonical proof-tier hierarchy (`T0`–`T3`), formal simulation and equivalence definitions, A–Z technical glossary, and repository-wide banned-jargon enforcement rules.  
> **RFC 2119 Convention**: The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHOULD**, **SHOULD NOT**, and **MAY** in this document are to be interpreted as described in RFC 2119 and RFC 8174.

## 1. Proof-Tier Constitution (`T0 / T1 / T2 / T2.5 / T3` & Legacy `L1 / L2 / L2.5 / L3` Unification)

### 1.1 Resolution of Historical `L2.5` Terminology Drift

Earlier repository documents contained three mutually inconsistent definitions of `L2.5`: (a) mechanical Rust-to-Lean source extraction via Aeneas, (b) translation validation, and (c) byte-level comparison of 28 wire constants between Rust and Lean. Calling a literal constant check `L2.5` or "Translation Validation" constitutes terminology inflation and is **STRICTLY PROHIBITED**.

All specifications, Lean 4 module headers (`[Evidence: ...]`), Rustdoc comments, and status ledgers **MUST** use the unified academic assurance taxonomy owned by [Verification & Proof Matrix](../concepts/VERIFICATION_AND_PROOF_MATRIX.md). Where legacy `L*` labels appear for cross-referencing, they **MUST** obey this exact mapping:

- Tier `T0` — **Constant & Schema Parity** (legacy alias `L0-Parity`, *NEVER `L2.5`*): Automated script checking byte-for-byte equality of wire constants, opcodes, bitmasks, and domain-separation tags between Rust source (`gift-tcb-core`, `gift-verdict-mux`) and Lean specifications (`TcbWireConstants.lean`). Establishes prevention of literal constant drift; does **NOT** prove semantic refinement, functional correctness, memory safety, or translation validation of any Rust function. Status: **Active** (28/28 wire constants checked).
- Tier `T1` — **Abstract Mechanized Model** (legacy alias `L1`): Standalone Lean 4 formalization of abstract language, type/effect, memory, IR, or protocol models verified with zero `sorry`, zero `admit`, and only standard Lean axioms (`propext`, `Classical.choice`, `Quot.sound`). Establishes internal mathematical consistency and soundness of the *design model*; does **NOT** prove that the Rust compiler, runtime, or TCB implementation refines the Lean model. Status: **Active** (Mechanized Lean 4 library).
- Tier `T2` — **Independent Certificate Checking** (legacy alias `L2`): Mechanical export of per-artifact proof certificates (`GFC3-v1 Raw`) or wire-level witnesses from Wall 1, independently checked fail-closed by air-gapped Wall 2 microkernels (`gift-verifier` + `gift-verdict-mux`). Establishes soundness of each *checked artifact's* verification condition relative to the Wall 2 verifier TCB; does **NOT** verify the Wall 1 compiler itself or prove full source-to-machine-code semantic preservation across uncertified passes. Status: **Partial** (Gate 1 GFC3 core live; Gates 2–4 end-to-end wiring tracked in `OPEN_GAPS.md`).
- Tier `T2.5` — **Mechanical Source-to-Proof Extraction** (legacy alias `L2.5`, *strictly reserved*): Mechanical translation of concrete executable Rust MIR (e.g., via Charon/Aeneas) into pure functional Lean 4 definitions accompanied by machine-checked refinement proofs against the `T1` specification. Establishes machine-checked functional correctness of the *actual Rust implementation* (e.g., `gift-tcb-core`) relative to the Lean spec; does **NOT** verify `rustc`/LLVM lowering from Rust MIR to target machine code. Status: **OPEN — NOT CLAIMED**.
- Tier `T3` — **Certified Compilation / Machine-Checked Translation Validation** (legacy alias `L3`): End-to-end machine-checked semantic refinement from `.gift` source operational semantics through every optimization pass to emitted target machine code (CompCert / CakeML / verified translation validation bar). Establishes full source-to-binary semantic preservation (up to hardware and ISA model assumptions); does **NOT** eliminate hardware side channels, physical faults, or unformalized human intent errors. Status: **OPEN — NOT CLAIMED**.

### 1.2 Hard Normative Rules on Proof-Tier Claims

1. **Zero Constant-Parity Inflation**: Any file, script, or comment performing cross-language constant comparison **MUST** be labeled `[Evidence: T0 Constant Parity]`. It **MUST NOT** be described as `L2.5`, `Translation Validation`, or `Rust-to-Lean Semantic Equivalence`.
2. **Mandatory Lean Header Tag**: Every `.lean` module in `proofs/lean4/` **MUST** declare an explicit evidence tag in its `/-! ... -/` header (e.g., `[Evidence: T1 Abstract Model]` or `[Evidence: T0 Constant Parity]`) and include a `## Non-Goals` section stating what is *not* proved.
3. **Evidence Lattice & Anti-Laundering Law**: Assurance levels form a strict total order:
   $$\text{Proven} \;>\; \text{Dst} \;>\; \text{Trust}$$
   A component **MUST NOT** upgrade a `Dst` (Deterministic Simulation Testing) or `Trust` (unverified/FFI) verdict into `Proven` (`E-VER-LAUNDER`).

## 2. Formal Simulation & Equivalence Taxonomy

To prevent conflation of fundamentally different semantic relations in specifications, Lean 4 proofs, and compiler documentation, authors **MUST** strictly distinguish the following six relations between a source labeled transition system $S = (\Sigma_S, s_0, \to_S)$ and a target system $T = (\Sigma_T, t_0, \to_T)$:

| Relation | Formal Definition | Directionality | Observable Scope | Required Naming | Prohibited Misuse |
| :--- | :--- | :---: | :--- | :--- | :--- |
| **Forward Simulation** (`ForwardSim`) | $\exists \mathcal{R} \subseteq \Sigma_S \times \Sigma_T$ such that $(s_0, t_0) \in \mathcal{R}$ and $\forall s, s', t, e.\; s \mathcal{R} t \land s \xrightarrow{e}_S s' \implies \exists t'.\; t \xrightarrow{e}^*_T t' \land s' \mathcal{R} t'$ (plus final-state preservation). | One-way ($S \to T$) | Observable events $e$ & exit codes | `ForwardSimulation` / `ForwardSim` | **MUST NOT** be named `Bisimulation` or `Equivalence`. (Note: under `DeterministicLts T`, `ForwardSim` implies backward trace inclusion via Leroy 2009 §2.1, which **MUST** be stated explicitly as a derived corollary.) |
| **Backward Simulation** (`BackwardSim`) | $\exists \mathcal{R}$ such that every target step $t \xrightarrow{e}_T t'$ from related states is matched by a source derivation $s \xrightarrow{e}^*_S s'$ (with receptiveness/progress conditions). | One-way ($T \to S$) | Observable events $e$ & exit codes | `BackwardSimulation` / `BackwardSim` | **MUST NOT** be conflated with `ForwardSim` when target is non-deterministic. |
| **Bisimulation** (`Bisim`) | A relation $\mathcal{R}$ where **both** $\mathcal{R}$ is a forward simulation ($S \to T$) **and** $\mathcal{R}^{-1}$ is a backward simulation ($T \to S$). | Bidirectional ($S \leftrightarrow T$) | Full branching & observable trace structure | `Bisimulation` / `WeakBisimulation` | **MUST NOT** be used unless both forward and backward transfer obligations are explicitly proved on concrete semantics. |
| **Value Equivalence** | For all terminating inputs $x$, $\text{eval}_S(x) = v \iff \text{eval}_T(x) = v$. | Extensional | Final return value only | `ValueEquivalence` | **MUST NOT** be claimed to preserve side effects, traps, non-termination, or timing/leakage traces. |
| **Observable-Trace Equivalence** | $\text{Traces}(S) = \text{Traces}(T)$ over all external I/O, trap, and effect events (including diverging traces). | Bidirectional | External I/O, traps, and effect events | `TraceEquivalence` | **MUST NOT** be conflated with constant-time leakage equivalence unless `(pc, mem_addr, branch)` leakage events are included in the trace alphabet. |
| **Cost Equivalence vs. Cost Refinement** | **Cost Equivalence**: $\text{cost}_T(x) = \text{cost}_S(x)$ (exact tick/allocation identity). **Cost Refinement**: $\text{cost}_T(x) \le \text{cost}_S(x)$ (monotone upper bound, Calf/AARA sense). | Equality vs. Partial Order ($\le$) | Ticks, fuel, heap allocations, or leakage profile | `CostEquivalence` vs. `CostRefinement` | Optimizing passes establish **Cost Refinement** ($\le$), not Cost Equivalence ($=$). Constant-time units require **Leakage-Trace Equivalence** ($\text{Leak}(x_1) = \text{Leak}(x_2)$ for public-equivalent inputs), not merely Value Equivalence. |

**Honest Modeling Rule**: When formalizing machine or ALU semantics in Lean 4, bitwise operations (`ctXor`, `ctOr`, shifts) **MUST** be modeled over `BitVec N` (or explicitly declared uninterpreted functions). Approximating bitwise operations with integer arithmetic (`|a| - |b|` or `a + b`) is **PROHIBITED**.

## 3. Canonical Technical Glossary (A–Z)

### A
- **AARA (Automatic Amortized Resource Analysis)**: Potential-method static cost analysis using fixed-degree ($d \le 2$) binomial-basis linear programming (Hoffmann, Aehlig & Hofmann, TOPLAS 2012) to infer polynomial upper bounds on heap allocations or fuel ticks.
- **Anti-Vacuity (`REQ_ANTI_TAUT` / `OP_ANTI_TAUT`)**: Verification requirement ensuring that a contract's precondition is satisfiable, preventing vacuous proofs where `false => P` certifies an arbitrary postcondition `P`.
- **ASI (Automatic Semicolon Insertion — Three-Law Continuation)**: Deterministic lexical rule inserting virtual separators (`VS`) at LF boundaries without requiring explicit `;` tokens (`E-LEX-NO-SEMI`), governed by three LL(1)-decidable continuation laws.

### B
- **`Bitemporal<T>`**: Immutable dual-timeline value wrapper pairing **valid time** (when a domain fact holds in the real world) with **transaction/system time** (when the fact was recorded under a monotonic `epoch_id`). Enables deterministic as-of point-in-time auditing, retroactive adjustment without mutating committed history, and bit-exact `GSP2`/`GFTREC01` replay across regulated ledgers and clinical records.

### C
- **CALM Theorem & Escrow CRDT**: Consistency As Logical Monotonicity (Hellerstein et al., CACM 2020) combined with bounded Escrow CRDTs (Balegas et al., EuroSys 2015), classifying distributed operations into `0 RTT` monotone, `0 RTT` bounded-escrow, or `>= 1 RTT` synchronized (`EpochBarrier`) tiers.
- **Causal Quadruple (`gift.causal_quadruple.v1`)**: Deterministic, content-addressed JSONL record `(L0 Intent AST/Span, L1 Mid-IR & Constraints, L2 Proof/MARCO-MUS Counterexample, L3 Physical Cost Profile)` exported by `giftc inspect --export-causal-quadruple` for observability and training pipelines. See also **Dual-Regulator Causal Quadruple**.
- **Constant-Time Unit (`.text.gift_ct`)**: Compiled code section containing operations over `CryptoSecret` (`Secret<T>`) subject to `G-CT-1..G-CT-7` program-counter, memory-address, trap-oracle, and residue non-interference checks (`gift-mk-crypto-ct`), branchless ALU lowering, and CI relational verification (BINSEC/Rel, `dudect`).
- **`Crdt<S>`**: Conflict-Free Replicated Data Type parameterized by a bounded join-semilattice state `S` satisfying commutativity, associativity, and idempotence ($a \sqcup b = b \sqcup a$, $(a \sqcup b) \sqcup c = a \sqcup (b \sqcup c)$, $a \sqcup a = a$). Enables `0 RTT` coordination-free replication under the CALM theorem and pairs with `HoldLease<Q>` for bounded-escrow invariant preservation without global locks.
- **`CryptoSecret` vs. `PrivacyPhi`**: MECE partition of sensitive data domains:
  - **`CryptoSecret` (`Secret<T>`)**: Low-level cryptographic keys, MAC secrets, nonces, and tokens governed by hardware/microarchitectural non-interference—confined to locked, non-dumpable `SecretArena` memory, routed exclusively to `DirectCtNative` (`.text.gift_ct`), rejected across `GFABI1` (`E-ABI-SECRET-EXPORT`) and persistence (`E-SEC-PC-PERSIST`), and volatile-zeroized on drop.
  - **`PrivacyPhi`**: High-level regulated personal, clinical, or payment data (e.g., HIPAA PHI, GDPR PII, PCI-DSS) governed by purpose limitation, consent/retention epochs, audit-log redaction, and cryptographic shredding (envelope encryption) in Zone B/C—persistable in encrypted `GSP2` stores under explicit policy gates without requiring `.text.gift_ct` branchless ALU lowering on every business field.
- **CSpace (`CapHandle`)**: seL4-inspired unforgeable capability table in the host runtime indexed by `(slot_idx: u32, generation: u32)`, replacing caller-asserted capability bitmasks across the C-ABI boundary.

### D
- **`decide` Hole (`OpCode::DecideHole`)**: First-class typed synthesis hole preserving expected type, lexical bindings, and dominating `path_constraints` in IR. Resolved by the solver into four states (`Unique`, `Ambiguous`, `Unsat` with MARCO MUS/MCS, or `FuelExhausted`). Production builds reject all unresolved `DecideHole` nodes fail-closed.
- **Direct-IR Dual-Lane Architecture**: Compilation strategy emitting target machine code directly from `GPQ-SSA` (via native encoders, Cranelift, or Wasm32) as the primary execution path, with `Rust-0` source emission serving as an optional auditable ejection lane.
- **DST (Deterministic Simulation Testing)**: Seed-controlled execution of concurrent and distributed Gift programs using virtual monotonic clocks, deterministic PRNGs, and fault injection. Produces `Dst`-level evidence (`Proven > Dst > Trust`).
- **Dual-Regulator Causal Quadruple**: Extended provenance contract over `gift.causal_quadruple.v1` uniting two orthogonal oversight planes into a single content-addressed record: (1) the **Technical Verification Regulator** (`L0` Intent AST/`GFTSPAN1`, `L1` Mid-IR & MVS-2A/effect constraints, `L2` `GFC3-v1` proof or MARCO-MUS counterexample, `L3` physical AARA/cost profile) and (2) the **Domain Compliance Regulator** (policy attestation, `GFTREC01` execution trace, `Bitemporal<T>` audit epoch, and `VerdictMux` evidence tier).

### E
- **Evidence Lattice**: Strict assurance ordering `Proven > Dst > Trust`. Violations trigger `E-VER-LAUNDER`.

### F
- **Fail-Closed**: Security invariant requiring any unrecognized opcode, reserved flag bit, truncated frame, expired budget, or missing cryptographic signature to result in immediate rejection rather than silent fallback or success.

### G
- **`GFABI1`**: Canonical declaration-order struct layout and C-ABI calling convention specification for cross-language interoperability, enforcing `ZERO-PAD-INVARIANT` and 1-byte `0x00` materialization for `ZstImmortal` boundary and interior fields.
- **`GFC3-v1 Raw`**: Frozen binary proof-certificate format (48-byte little-endian header, topological Term DAG, explicit-length input clauses, and 8-opcode linear proof stream including Hinted-RUP, `EQ_CHAIN`, `FARKAS_I256`, `ANTI_TAUT`, and `RES_CONS`) verified by `gift-tcb-core`.
- **`GFCAS2-Pkg`**: Content-addressed package lock and capability manifest format pinning exact source digests, dependency graphs, and declared effect ceilings.
- **`GFI2-GUA`**: Canonical public-interface digest hashed over normalized public function signatures, generic parameters, effect rows, zones, contracts, and wire-tagged types to enable sound Salsa-style incremental early cutoff.
- **`GFTSPAN1`**: Binary source-span provenance table (`16B` header + `N x 8B` byte spans + optional multi-file index) preserved across optimization passes and embedded in compiled artifacts (`.gift_span`, `__GIFT,__span`, `.gftspan`, Wasm `"gift_span"`).
- **`GFTREC01`**: Authenticated binary flight-recorder and deterministic regression trace frame format (`32B` file header + `48B` chained frame headers + `GFCBOR1` payload + `32B` `tail_chain_blake3`).
- **`GPQ-SSA` (`UpqNode`)**: Gift's unified 16-byte (`align(16)`) SSA intermediate representation spine encoding opcode, Zone, `UnwindTier`, multiplicity grade, and operand indices alongside cold Structure-of-Arrays (SoA) side tables.

### H
- **`HoldLease<Q>`**: Strictly linear ($\Box_1$, multiplicity $q = 1$) escrow or reservation capability token parameterized by a conserved quantity `Q` (currency, inventory, quota, or bounded-escrow CRDT slice). Created by atomically debiting an available balance into a held state and **MUST** be consumed exactly once on every CFG path—either via `commit` or `release`—guaranteeing exact conservation without leaked holds or double-spends (`E-MEM-LINEAR-EARLY-EXIT`).

### J
- **$\mathbf{JPI}_5$ (Five-Component Joint Principal Inference)**: Single-fixpoint Rank-1 type inference computing $(\tau, q, \varepsilon, \phi, \kappa)$ — monotype, multiplicity grade, effect/error row, octagonal refinement postcondition, and negative-capability vector.

### M
- **MARCO MUS / MCS**: Algorithm (Liffiton et al., Constraints 2016) for enumerating Minimal Unsatisfiable Subsets (MUS — irreducible conflicting constraints) and Minimal Correction Subsets (MCS — minimal sets of clauses whose relaxation restores satisfiability) on unsatisfiable contracts or `decide` holes.
- **MVS-2A (Mutable Value Semantics — Two-Axis)**: Memory model combining copy-on-write value semantics with Perceus reference-counting reuse and strict linear/affine multiplicity tracking, eliminating garbage-collection pauses and explicit lifetime syntax.

### O
- **Observability Symmetry**: Architectural law requiring every compiler-hidden mechanism (Perceus `InPlaceReuse` vs. `CowFallback`, integer bitwidth narrowing, struct packing, cold-path outlining, CALM epoch barriers) to project deterministically through `GFTSPAN1` to LSP `inlayHint`, MCP tools, and CLI `--export-causal-quadruple` from a single source of truth.
- **`Outcome4` vs. `UnwindTier`**: MECE separation of runtime result values from compile-time unwinding mechanics:
  - **`Outcome4`**: Runtime 4-state result semilattice (`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`) materialized across `GFABI1` as a fixed 24-byte (`align = 8`) record written via caller `OutPtr`. Encodes *what* an operation returned (`FAIL` for typed recoverable errors via `?`, `CANCEL` for cooperative cancellation/budget exhaustion, `HALT` for deterministic traps such as `ArithFault 0x0010..0x0015` or Zone C Panic Firewall catches).
  - **`UnwindTier`**: Compile-time 2-bit IR metadata field (`UpqNode.meta.UnwindTier`) governing *how* linear resources ($\Box_1$) and stack frames clean up on early exit: `NoUnwind (00)` ↔ `Tier L-Strict` (Zone A default; early exit with live $\Box_1$ rejected via `E-MEM-LINEAR-EARLY-EXIT`), `TypedErr (01)` ↔ `Tier L-Iso` (synchronous zero-alloc LIFO cleanup), `BoundedAbort (10)` ↔ `Tier L-Adj` (async/persisted LIFO compensation frames on `CausalFrame` with `SuppressedCleanupRing<4>`), and `HostPanic (11)` ↔ Zone C FFI Panic Firewall.

### P
- **`PageLease<4096>`**: Strictly linear ($\Box_1$, multiplicity $q = 1$) specialization of `BufLease<S, 4096>` (`S ∈ {Idle, Submitted, Completed}`) granting exclusive ownership of a single 4 KiB page-aligned DMA/storage buffer. Prevents user-space aliasing during in-flight `io_uring`/IOCP/NVMe page I/O and guarantees `OrphanDmaTable` custody on cancellation until the terminal completion event returns the page.
- **Perceus Three-State Header**: Heap object metadata pair `(rc_word: i64, scoped_freeze_cnt: u16)` permitting strictly monotone state transitions: local positive RC (`r > 0`), escaped atomic negative RC (`r < 0`), and permanently frozen absorbing state (`r == 0`, valid only for `PureFrozen` types when `f == 0`). In-place reuse is legal if and only if `r == 1 && f == 0`.
- **`PlaceTrie`**: Hierarchical path-disjointness static analyzer verifying non-aliasing for simultaneous mutable projections.
- **`PolyZone`**: Zone-polymorphic signature whose effective execution zone resolves to the least upper bound ($\sqcup$) of its caller's zone and its instantiated effect-row ports (`Zone A <: Zone B <: Zone C`). Allows pure generic combinators and domain helpers to execute in Zone A (`core_m0`) when called with empty effects and lift seamlessly to Zone B/C when supplied with effectful `port` parameters, with zero code duplication and zero new keywords.
- **`PureFrozen`**: Structural immutability capability guaranteeing that a type satisfies `Send(T) ∧ !HasLinear(T) ∧ !HasArena(T) ∧ !HasInteriorMut(T) ∧ !HasFinalizer(T)` and may safely transition to the permanent `rc_word == 0` shared state.

### R
- **`Rust-0`**: `#![no_std]` / `#![forbid(unsafe_code)]` Rust 2024 source-ejection target governed by 16 static conformance rules with zero `#[allow(...)]` suppressions.

### S
- **`S1–S4` Seams**: The four permanently frozen ABI seams separating Core from Extension planes (`spec/07` §5):
  - **`S1` (`GFPORT1`)**: 96-byte (`align = 8`) port-invocation frame carrying `op_flags`, `GFCBOR1` payload pointers, `BudgetEntryV1` slice pointer, `causal_seq`, and 24-byte `Outcome4` under Panic Firewall protection.
  - **`S2` (`BudgetEntryV1`)**: 24-byte (`align = 8`) monotonic resource budget descriptor (`resource_kind` `1..8` covering `CPU_FUEL`, `HEAP_BYTES`, `IO_OPS`, `IO_BYTES`, `LOGICAL_TIME_NS`, `PROOF_STEPS`, `SPAWN_TASKS`, `GFTREC_BYTES`, plus `0x8000..=0xFFFF` custom) checked by Core on return (`consumed_before <= consumed_after <= limit`).
  - **`S3` (`GFC3-v1 Raw EXT_CALL`, `0b110`)**: Read-only dependency-injected extension verifier slice (`&[ExtCheckerFn]`) with zero reverse dependency into `gift-tcb-core`, billed against the `16 * (48 + payload_len)` step quota and audited via `invoked_ext_mask: u16` (`E-MUX-EXT-MASK`).
  - **`S4` (`UpqViewV1`)**: 208-byte (`align = 8`) `#[repr(C)]` read-only zero-copy view exposing the 10 SoA slices of a `GPQ-SSA` module across dynamic library boundaries.
- **`Secret<T>`**: Surface type for `CryptoSecret`, confining cryptographic material to `SecretArena` (guarded, locked, non-dumpable memory) and `.text.gift_ct` constant-time code units.
- **Selective Control**: Language design principle keeping the human-facing surface syntax minimal (21 frozen keywords) for expressing intent, contracts, and boundaries while delegating mechanical representation choices to the compiler under Observability Symmetry.

### T
- **`T0–T3` Proof Tiers**: Unified four-level (plus `T2.5`) assurance hierarchy defined normatively in Section 1 (`T0` Constant & Schema Parity, `T1` Abstract Mechanized Model, `T2` Independent Certificate Checking, `T2.5` Mechanical Source-to-Proof Extraction, `T3` Certified Compilation / Translation Validation).

### U
- **`UnwindTier`**: See **`Outcome4` vs. `UnwindTier`**.

### V
- **`VerdictMux` (`tcb/gift-verdict-mux`)**: Air-gapped Wall 2 aggregator that combines `SealedGateReport` receipts from all 4 verification gates, enforcing unified `artifact_sha256` binding, distinct `GateId` coverage, and fail-closed `OverallVerdict` computation.

### W
- **Wall 1 (Untrusted Producer Plane)**: Compiler (`giftc`), optimizer, SMT/portfolio solvers, LSP/MCP server, code generators, and host runtime. Permitted to use audited third-party dependencies behind feature gates; treated as untrusted by Wall 2.
- **Wall 2 (Trusted Computing Base — TCB)**: Air-gapped, zero-external-dependency, `#![no_std]` (library crates), `#![forbid(unsafe_code)]`, SLOC-bounded independent verifier (`gift-tcb-core`, `gift-verdict-mux`, `gift-verifier`, and 12 domain microkernels `tcb/gift-mk-*`).

### Z
- **Zone A (Pure Deterministic Core)**: Total, terminating, deterministic, `#![no_std]`-compatible domain logic with zero ambient I/O, zero `ptr2int`, strict `decide`, and full `GFC3-v1` verification eligibility.
- **Zone B (Managed Application & Effect Orchestration)**: General-purpose application logic with explicit algebraic effects (`port`/`handle`), structured concurrency, bounded I/O capabilities, and DST verification.
- **Zone C (Isolated FFI & Hardware Adapter Plane)**: Strictly quarantined boundary layer partitioned into two MECE sub-planes:
  - **`ZoneC-Safe`**: Pure `#![forbid(unsafe_code)]` Gift or safe Rust 2024 host glue enforcing `Untrusted<T>` ingress validation, `CapHandle` authorization, `MXCSR`/`FPCR` hygiene, and `GFABI1` Panic Firewalls (`Outcome4::HALT`).
  - **`ZoneC-UnsafeFFI`**: Audited `unsafe` native FFI, OS syscall, hardware MMIO/DMA, and driver bindings (e.g., `gift-secret-mem`, `gift-ffi-bridge`, or `trusted_native.lock`-pinned native libraries), confined behind Level 0 SFI (`RLBox`/`Wasm-Det`), Level 1 hardware isolation (`MPK + Seccomp`/`CHERI`), or `IsolatedPool` IPC and monotonically downgraded to `Trust` in `VerdictMux`.

## 4. Repository-Wide Banned Jargon & Replacement Policy

All active documentation (`README.md`, `docs/` excluding `docs/archive/` and `docs/adr/superseded/`, `spec/`, `proofs/`, and `crates/`) **MUST** pass automated professionalism lint checks (`PROF-01`–`PROF-14`). The following categories of terminology are **PROHIBITED** in active files, filenames, public symbols, and emitted code comments:

| Category | Lint Rule | Prohibited Content Pattern | Approved Normative Replacement |
| :--- | :---: | :--- | :--- |
| **Internal Sprint & Campaign Diaries** | `PROF-01` | Numbered sprint/campaign identifiers, parallel execution track IDs, internal review round numbers, or chronological work-item labels | Release version numbers (`v0.2.0`, `v1.0`) or concrete subsystem/invariant names (e.g., `GPQ-SSA Optimization Tests`). |
| **Obsolete Codenames & Commit Snapshots** | `PROF-01` | Retired internal workspace codenames, legacy numeric test-suite codenames, ephemeral draft version labels, or raw legacy commit hashes in normative prose | `Dual-Wall Workspace DAG` (actual crate count from `Cargo.toml`), `Conformance Suite`, or semantic release tags. |
| **Marketing & Self-Awarded Superlatives** | `PROF-02` | Self-congratulatory quality adjectives, hype acronyms, grand manifesto titles, or informal crate-catalog nicknames | Falsifiable technical names: `multi_target_codegen_spec`, `rust0_emitter`, `RUST0_AUDIT_MAX_BPS`, `audited_crate_catalog`, `compiler_algebra`. |
| **Non-RFC-2119 Colloquial Rhetoric** | `PROF-02` | Dramatic or colloquial imperatives, medical/surgical metaphors, or informal slang | RFC 2119 normative English: `MUST`, `MUST NOT`, `normative invariant`, `remediation target`, `split-brain fault`. |
| **Local Host / Sandbox Paths** | `PROF-03` | Absolute developer workstation or ephemeral container workspace paths (user home directories, CI scratch roots, build-sandbox prefixes) | Repository-relative paths (`spec/06_VERIFICATION_AND_WALL2_TCB.md`) only. |
| **Proof-Tier Inflation** | `PROF-04` | Labeling cross-language constant-parity scripts as `L2.5` or `Translation Validation` | `T0 (Constant & Schema Parity)` (`verify_tcb_constant_parity.py`). Reserve `T2.5`/`L2.5` strictly for mechanical Rust-to-Lean extraction (currently open). |
| **Simulation Mislabeling** | `PROF-05` | Naming a one-directional `ForwardSim` module a bisimulation or full equivalence | `AbstractForwardSimulation` (and explicitly note when uninstantiated on concrete backends). |
| **Mixed-Language Active Trunk** | `PROF-06`, `PROF-07` | Non-English prose inside `crates/**/*.rs`, `proofs/**/*.lean`, or canonical English `docs/` | Pure technical English on the canonical trunk; place translations exclusively under `docs/i18n/<locale>/`. |
| **Non-RFC-1574 Rustdoc Openers** | `PROF-10` | Imperative or filler Rustdoc openings (`/// This function computes ...`, `/// Compute ...`, `/// Decode ...`) | Third-person singular verb phrases: `/// Computes ...`, `/// Decodes ...`, `/// Verifies ...`. |
