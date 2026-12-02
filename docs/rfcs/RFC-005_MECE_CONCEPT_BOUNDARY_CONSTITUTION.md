> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)

# RFC-005: Dual-Axis MECE Concept Boundary Constitution

| Metadata | Value |
| :--- | :--- |
| **RFC Number** | `RFC-005` |
| **Status** | Normative Constitution (`Gift Core v1.0`) |
| **Scope** | All 10 Architectural Pillars (`spec/`, `spec/machine/`, `crates/`, `tcb/`, `bin/`, `proofs/lean4/`, `docs/`) |
| **Normative Language** | `MUST`, `MUST NOT`, `SHALL`, `SHOULD`, and `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |
| **Visual Diagram** | [`G30: Dual-Axis MECE Concept Boundary Constitution`](../diagrams/mmd/G30_mece_boundary_constitution.mmd) · [`Diagram Catalog (L0–L2)`](../diagrams/DIAGRAM_CATALOG_L0_L2.md) |

## 1. Purpose & Constitutional Law

Every architectural defect in a programming language specification or compiler workspace traces back to one of two boundary failures: overlapping ownership between sibling concepts, or unclosed edge cases inside a single concept. This RFC establishes Gift's permanent **Dual-Axis MECE (Mutually Exclusive, Collectively Exhaustive) Concept Boundary Constitution** as a mandatory acceptance gate for all specifications, IR schemas, runtime contracts, verifier kernels, and documentation. The ten-pillar boundary partition is visualized in [`G30_mece_boundary_constitution.mmd`](../diagrams/mmd/G30_mece_boundary_constitution.mmd).

### 1.1 The Dual-Axis MECE Law

1. **Axis A — Containing Boundary (Sibling Partition)**: At every architectural layer, sibling concepts `MUST` form a pairwise-disjoint, collectively exhaustive partition of their enclosing domain. Dual ownership (two mechanisms claiming authority over the same input) and orphan constructs (valid inputs falling outside all declared categories) are constitutional defects.
2. **Axis B — Intrinsic Boundary (Internal Closure)**: Inside every individual concept, its internal states, variants, lattice elements, transitions, error modes, and resource ceilings `MUST` be mutually exclusive, total, and fail-closed. Implicit fallthroughs, undocumented edge cases, and silent downgrades are forbidden.
3. **Single Machine-Readable Authority**: Where a concept has both a machine-readable registry (`spec/machine/*.json`, `spec/machine/grammar_21word.ebnf`, `Cargo.toml`, `std/MANIFEST.json`) and prose documentation, the machine-readable artifact is the sole source of truth. Prose `MUST` reference rather than duplicate canonical registries.

## 2. Pillar 1: Surface Syntax, 21-Word Keyword Partition & Namespace Disjointness

### 2.1 Containing Boundary

- **Single Lexer SSOT**: All frontend consumers (parser, `gift fmt`, `gift doc`, `gift lint`, module loader) `MUST` consume the single canonical lexer output (`<= u32::MAX` bytes, valid UTF-8, zero NUL `U+0000`, all 12 Bidi control codepoints rejected with `E-LEX-BIDI`, `\r\n` normalized to `\n`, bare `\r` rejected with `E-LEX-CR`).
- **Canonical 21-Word Keyword Partition (`17 + 2 + 2 = 21`)**: All ASCII lowercase word tokens partition into five disjoint sets:
  1. `GlobalReserved` (17): `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within`.
  2. `ContextualKeyword` (2): `in` (`for Pat in Expr`), `by` (derive, effect clause, capability bound).
  3. `LoopOnlyKeyword` (2): `break`, `continue` (legal only inside `for`, resetting across `fn`, lambdas, and `check` bodies; `E-SYN-LOOP-CTRL-OUTSIDE`).
  4. `ForbiddenLegacyKeyword`: Hard-rejected non-suppressible tokens (`unsafe`, `usize`, `isize`, `let`, `mut`, `var`, `if`, `while`, `return`, `async`, `await`, `pub`, `export`, `use`, `as`).
  5. `LowerIdent`: All remaining `[a-z][A-Za-z0-9_]*` and `_[a-z0-9][A-Za-z0-9_]*` identifiers.
- **Namespace Disjointness**: `UpperIdent` (`TypeNS`), `LowerIdent` (`ValueNS ⊎ ModNS`), and `Underscore` (`_`) are lexically disjoint; within any lexical scope $S$, $\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$ (`E-RES-MOD-VAL-COLLISION`), and double underscores `__*` are universally rejected (`E-LEX-DOUBLE-UNDERSCORE`).

### 2.2 Intrinsic Boundary

- **Literal Closure (7 Classes)**: `IntLit`, `DecLit` (exact decimal `Decimal<S>` or IEEE float per context), `FloatLit` (scientific notation `e`/`E` to IEEE 754-2019), `UnitLit` (integer or decimal magnitude + unit suffix), `StringLit`, `InterpString` (`\{Expr}` with distinct `StringStart`/`StringMid`/`StringEnd` tokens), and `BoolLit`.
- **ASI & Pratt Closure**: The ASI Mealy machine operates over `(Start | CanTerm) × DelimStack(Paren | Bracket | Brace)` with the exact 10-token continuation set $T_{\text{cont}} = \{ \texttt{.}, \texttt{|>}, \texttt{??}, \texttt{else}, \texttt{by}, \texttt{->}, \texttt{||}, \texttt{\&\&}, \texttt{==>}, \texttt{<==>} \}$ (excluding `-`, `|`, `+`, `*`, `/`, `(`, `[`) and parser-driven generic `>`/`>>` termination. Expression parsing is frozen to 18 Pratt precedence levels (`bp 1..35`) with lvalue-only assignments (`E-SYN-CHAIN-ASSIGN`) and `|>` trailing `?` auto-lifting.
- **Zero-Keyword Visibility Lattice**: $\text{private(\_)} \sqsubset \text{pkg} \sqsubset \text{workspace} \;(\texttt{workspace.gift}) \sqsubset \text{public} \;(\texttt{lib.gift})$. `_`-prefixed top-level items and record fields are module-private (`E-VIS-PRIVATE-ITEM`, `E-VIS-PRIVATE-FIELD`); `_`-prefixed sum variants and `port` methods are forbidden so external exhaustiveness and port satisfaction remain intact.

## 3. Pillar 2: Type System (`GiftTy`), `CapVec5`, Multiplicity `{0, 1, ω}` vs `Affine` & Dual Taint Lattice

### 3.1 Containing Boundary

- **Closed `GiftTy` Universe**: Every type belongs to exactly one kind: fixed-width integers (`U8..U128`, `I8..I128`; no `usize`/`isize`), IEEE 754-2019 floats (`F32`, `F64`), exact fixed-scale `Decimal<S>`, `Bool`, `Unit`, UTF-8 `Str`, fixed arrays `Array<T, N>`, slices `[T]`, optionals `T?`, tuples, nominal records/sums with `#N` wire tags and `#k: _` tombstones, function types, object-safe `port` interfaces (`E-PORT-NOT-OBJ-SAFE`), and Zone C `PtrInt` (`E-ZONE-PTRINT-FORBIDDEN`).
- **5-Axis Capability Vector (`CapVec5`)**: Every type carries a 5-bit boolean vector `k(T) = (Copy, Send, Codec, Persisted, PureFrozen)` satisfying the implication invariant $\text{Persisted}(T) \implies \text{Codec}(T) \land \text{Send}(T)$. `JPI_5` Rank-1 principal inference infers `(type, multiplicity, effect_row, octagon_refinement, cap_vec)` under deterministic complexity budgets (`E-TYP-BUDGET-EXCEEDED`), rejecting polymorphic recursion (`E-TYP-POLY-RECURSION`) and orphan/overlapping coherence (`E-COH-ORPHAN`, `E-COH-OVERLAP`).

### 3.2 Intrinsic Boundary

- **Multiplicity Semiring `{0, 1, ω}` vs IR `MultGrade` (`Affine`)**:
  - At the source/type-checking semiring level, bindings carry grades in $\{0 \text{ (Zero/Erased)}, 1 \text{ (Linear, exact-once)}, \omega \text{ (Unrestricted)}\}$.
  - At the GPQ-SSA IR level (`UpqNode.meta.MultGrade`, 2 bits), grades partition into four disjoint states: `Zero(0)`, `Linear(1)` (must be consumed on every path, zero implicit drop), `Affine(2)` (at-most-once move, compiler-inserted deterministic `Drop` permitted), and `Unrestricted(3)` (freely copyable/shareable). Separating `Linear` from `Affine` ensures obligation-bearing handles (`TxScope`, `BufLease`) cannot be silently dropped on early exit (`E-MEM-LINEAR-EARLY-EXIT`).
- **Dual Orthogonal Taint Lattice**:
  - **Integrity Axis** (`Validated ⊑ StaleCache/StaleView ⊑ Untrusted`): External ingress (`Untrusted<T>`) and eventually consistent projections (`StaleCache<T>`, `StaleView<T>`) `MUST NOT` authorize Zone A state transitions without explicit validation or authoritative transactional re-read.
  - **Confidentiality Axis** (`Public ⊑ Secret`): `Secret<T>` enforces noninterference (`E-OBS-SECRET-LEAK`), forbids `Debug`/`Eq`/`Hash`/`Codec` derivation (`E-SEC-FORBIDDEN-IMPL`), forbids CPS suspension (`E-SEC-EXPOSE-CPS`, `E-SEC-PC-PERSIST`), and forbids crossing public/FFI ABIs (`E-ABI-SECRET-EXPORT`).

## 4. Pillar 3: Three-Zone Selective Control (`ZoneA`/`B`/`C`/`PolyZone`) & Canonical `S1–S4` Seams

### 4.1 Containing Boundary

- **4-Tag Zone Partition (`UpqNode.meta.ZoneTag`, 2 bits)**:
  - `ZoneA` (Core Decision): Pure, terminating (`E-EFF-NONTERM`), bounded-stack (`E-MEM-STACK-OVERFLOW`), zero-`CowClone` default, `Proven` evidence target.
  - `ZoneB` (Managed Orchestration): Effectful workflows (`by ...`), `PersistedCPS`, structured concurrency, `Proven` or gated `Dst` evidence.
  - `ZoneC` (Host & External Boundary): Capability-gated adapters and foreign bindings, always `Trust` evidence.
  - `PolyZone` (Zone-Polymorphic Pure Utility): Pure, effect-free generic helpers instantiated into the caller's zone without escalating caller privileges.
- **Zone C Internal Partition**: Zone C strictly splits into **`ZoneC-Safe`** (`#![forbid(unsafe_code)]` Rust host adapters implementing `port` contracts) and **`ZoneC-UnsafeFFI`** (foreign C/C++/OS/MMIO code confined behind Panic Firewall and Wasm-Det/RLBox sandboxes).
- **Monotone Call Law**: `ZoneA <: ZoneB <: ZoneC`; higher zones may invoke lower zones, while lower zones `MUST NOT` call or capture higher-zone handles (`E-ZONE-BOUNDARY`, `E-ZONE-CAPTURE-VIOLATION`).

### 4.2 Intrinsic Boundary (Canonical `S1–S4` Cross-Zone Seams)

| Seam | Direction | Mandatory Mechanical Contract |
| :--- | :--- | :--- |
| **`S1` Ingress Seam** | `ZoneC -> ZoneB` | Wraps all external payloads in `Untrusted<T>`, enforces bounded framing/decode limits, and converts host panics into `Outcome4.HALT` via Panic Firewall. |
| **`S2` Validation Seam** | `ZoneB -> ZoneA` | Strips `Untrusted<T>` via total validation, passes pure bounded values into Zone A kernels, and preserves evidence meet without laundering (`E-VER-LAUNDER`). |
| **`S3` Effect Dispatch Seam** | `ZoneB -> ZoneC-Safe` | Dispatches through typed `port` interfaces gated by explicit `OsRuntime` capability bits, `within` budgets, and tenant/fencing witnesses. |
| **`S4` Foreign Quarantine Seam** | `ZoneC-Safe -> ZoneC-UnsafeFFI` | Crosses `GFABI1`/`GFPORT1`, forbids zero-sized linear types (`E-ABI-LINEAR-ZST-FORBIDDEN`) and `Secret<T>` export (`E-ABI-SECRET-EXPORT`), and isolates `PtrInt`. |

## 5. Pillar 4: Memory Model (`InitState`, Perceus Saturation, `PlaceTrie` & NLL 64-Loan Cap)

### 5.1 Containing Boundary

Memory safety operates under **MVS-2A** (Mutable Value Semantics with automatic Perceus reference counting and zero user-facing lifetime annotations). Ownership, borrowing, reuse, and stack bounds are partitioned into four non-overlapping analyses: initialization tracking (`InitState`), lexical/non-lexical borrow disjointness (`PlaceTrie` + NLL), Perceus reuse insertion, and static frame bounding (`E-MEM-STACK-BOUND`).

### 5.2 Intrinsic Boundary

- **`InitState` 5-State Lattice**: Every local place occupies exactly one of five disjoint states: `{Uninit, Moved, PartialInit, Live, Frozen}`. Control-flow merges compute the monotone lattice join; linear values exhibiting mixed states across branches fail closed (`E-MEM-LINEAR-SPLIT-STATE`), and partial moves inside loops require full re-initialization (`E-MEM-PARTIAL-LOOP`).
- **Perceus Reference-Count Saturation**: Heap values maintain deterministic reference counts: `rc == 1` enables in-place mutation (`DropReuse`/`ReuseConstruct`); `rc > 1` triggers observable `CowCheck` copy-on-write (rejected inside `never: CowClone` scopes); `rc == RC_SATURATED` saturates permanently to immortal read-only status, eliminating counter wraparound and double-free vulnerabilities.
- **`PlaceTrie` & NLL 64-Loan Cap**: Simultaneous borrows are checked on a field- and index-granular `PlaceTrie` (`E-MEM-DISJOINT-FAIL`, `E-MEM-MOVE-WHILE-BORROWED`, `E-MEM-VIEW-ESCAPE`, `E-MEM-PROMOTE-FORBIDDEN`). Active loan depth is capped deterministically at `64` (`E-MEM-LOAN-LIMIT`), guaranteeing predictable compile times and bounded borrow-set memory.

## 6. Pillar 5: Effects, `Outcome4` vs `UnwindTier`, 6×6 Recovery, 5-Level Idempotency & CALM/`PersistedCPS`

### 6.1 Containing Boundary

- **`Outcome4` vs `UnwindTier` Orthogonality**:
  - `Outcome4` (`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`, 24B `GFABI1`) is the **semantic domain outcome semilattice** returned across function and service boundaries.
  - `UnwindTier` (`NoUnwind(0)`, `TypedErr(1)`, `BoundedAbort(2)`, `HostPanic(3)`, 2 bits in `UpqNode.meta`) is the **mechanical control-flow unwinding protocol** emitted by codegen.
  - Neither subsumes the other: `NoUnwind` functions may still return `Outcome4.FAIL` as a value, while `HostPanic` is trapped at `S1` and mapped to `Outcome4.HALT`.
- **CALM 3-Tier Monotonicity**: Distributed operations partition into **Tier 0** (coordination-free inflationary semilattices), **Tier 1** (causal/watermark-bounded reads), and **Tier 2** (non-monotonic operations requiring transactional or consensus barriers).

### 6.2 Intrinsic Boundary

- **6×6 Recovery Matrix**: Crossing the 6 failure origins (`DomainFail`, `BudgetExceeded`, `StructuredCancel`, `DeterministicTrap`, `ZoneCPanic`, `AmbiguousDispatch`) against the 6 recovery actions (`Propagate`, `BoundedRetry`, `LifoCompensate`, `SupervisorRestart`, `CircuitBreak`, `FencedOperatorHalt`) enforces one invariant: automatic retries are permitted **only** on `Outcome4.FAIL` (`DomainFail` / transient `BudgetExceeded`); `CANCEL` executes LIFO Saga compensation without retry; `HALT` (`DeterministicTrap` / `ZoneCPanic` / `AmbiguousDispatch`) freezes execution fail-closed for supervisor or fenced operator resolution.
- **5-Level Idempotency Partition**: `L0 Pure` (referentially transparent) -> `L1 Natural-Key Idempotent` (overwrite/set-union) -> `L2 Deduplicated Inbox` (transactional key ledger) -> `L3 Reconcilable` (external read-back status query) -> `L4 Opaque Non-Idempotent` (crash during dispatch escalates directly to `AMBIGUOUS_HALT`).
- **`PersistedCPS` (`GSP2`) Ceilings**: Live locals across suspension points `MUST` satisfy `Persisted(T)` (`E-CAP-NOT-PERSISTED`) and `MUST NOT` contain `Secret<T>` (`E-SEC-PC-PERSIST`). Checkpoints enforce hard ceilings: `256 KiB` frame bytes, `16` recursion depth, `256` compensation frames, `10,000` checkpoints per run, and `4 KiB` tenant-salted `CasRef` auto-offload.

## 7. Pillar 6: Single-Spine IR (`UpqNode`, 101 Opcodes, 17 Wire Formats & 12 Hash Domains)

### 7.1 Containing Boundary

All frontend lowering, optimization, verification, VM execution, and code generation share one canonical 128-bit GPQ-SSA spine (`spec/machine/upq_spine_v1.json`) and one canonical wire-protocol registry (`spec/machine/wire_protocols_v1.json`).

### 7.2 Intrinsic Boundary

- **128-Bit `UpqNode` Exact Bit Partition (`repr(C, align(16))`, 16B)**: `op:8` (`101` used / `155` reserved), `meta.ZoneTag:2`, `meta.UnwindTier:2`, `meta.MultGrade:2`, `meta.OperandEnc:2` (`Inline3 | Imm64 | ExtSlice | VecDesc`), `flags:16` (`15` defined flags including `IS_CFG_PINNED`, bit 15 `RESERVED_ZERO`), and three `u32` payload slots `a`, `b`, `c` (`0..128` bits contiguous, zero gaps), paired with 9 SoA side tables (3 hot, 2 warm, 4 cold).
- **101 Opcodes Across 8 Disjoint Families**: `ControlFlowAndSSA` (12), `ConstAndScalarCast` (12), `ArithBitwiseCmp` (24), `MemoryBorrowPerceus` (16), `AdtAndSlice` (12), `EffectsAndCps` (10), `ProofCostInfoFlow` (9), and `VectorAndAggregate` (6).
- **17+ Canonical Wire Formats**: Every binary header (`GFC3_v1_Raw_header` 48B, `GFUPQ1_header` 64B, `GFI2_GUA` 256B, `GFI2_PRIV_header` 48B, `Outcome4` 24B, `VWT_v1` 64B, `PWT_v1` 48B, `GFTREC01` 32B/48B, `GSP2` 64B/32B, `GFPORT1` 96B, `BudgetEntryV1` 24B, `UpqSliceRef` 16B, `UpqViewV1` 208B, etc.) has mechanically verified contiguous offsets and explicit version/magic bytes.
- **12 Cryptographic Hash Domains**: Every commitment uses a distinct null-terminated domain tag (`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`) across 12 non-overlapping domains (certificates, IR modules, interface digests, private caches, replay frames, CPS snapshots, CAS blobs, wire manifests, lockfiles, cron occurrences, operator audits, and decision ledgers), with SHA-256 reserved strictly for Wall 2 TCB/certificate commitments and BLAKE3 for Wall 1 caches, lockfiles, and runtime content addressing.

## 8. Pillar 7: Multi-Target Backends, Register Allocator Tiers & 4-Tier Wheel Quarantine

### 8.1 Containing Boundary

- **6+ Backend Lanes**: Direct native emitters (`x86_64` ELF64/PE32+/Mach-O64, `aarch64` ELF64, `riscv64` ELF64), deterministic `wasm32` (`Wasm-Det`), GPU compute `spirv`, Cranelift object emission (`cranelift-exe`), and zero-lock-in `#![no_std]` `#![forbid(unsafe_code)]` `rust0` / 3-Zone Cargo workspace ejection (`giftc eject`) alongside polyglot `giftc bindgen` (`rust`, `ts`, `py`, `wit`).
- **4-Tier Wheel Quarantine**:
  - **Tier 0 (Wall 2 TCB)**: `0` external crate dependencies, `#![no_std]` libraries, `#![forbid(unsafe_code)]`.
  - **Tier 1 (Wall 1 Compiler Core)**: Feature-gated, commercially permissive OSS crates (`cranelift`, `wasm-encoder`, `egg`, `blake3`, `clap`, `lsp-types`, etc.) checked against license policy (`E-LIC-FORBIDDEN`).
  - **Tier 2 (Zone C Standard Adapters)**: Industrial ecosystem wheels (`sqlx`, `tonic`, `rdkafka`, `tantivy`, `duckdb`, `jiff`, `moka`, `governor`) strictly behind `port` + Panic Firewall.
  - **Tier 3 (Untrusted External/FFI Code)**: OS-process, Wasm-Det, or RLBox isolated components.

### 8.2 Intrinsic Boundary

- **Register Allocator Tiers**: **Tier 0** (deterministic `UpqVm` virtual register/stack evaluator), **Tier 1** (fast linear-scan allocator for direct emitters), and **Tier 2** (Cranelift `regalloc2` optimizing allocator). All three tiers preserve identical `GFABI1` calling conventions, `ArithFault` trap semantics (`0x0010..0x0015`), and pre/post-optimization differential equivalence (`--verify-diff`).

## 9. Pillar 8: Verification (`T0–T3` Tiers, Evidence Lattice, Wall 2 `12+3` Crates & Lean 4 3-Axiom Cap)

### 9.1 Containing Boundary

- **Dual-Wall Workspace Isolation**: The 27-crate workspace partitions into **Wall 1** (`12` untrusted compiler/runtime/ops crates) and **Wall 2** (`15` isolated TCB crates = `12` `#![no_std]` domain microkernels `tcb/gift-mk-*` + `3` core verifier crates `crates/gift-tcb-core`, `tcb/gift-verdict-mux`, `bin/gift-verifier`). Zero dependency edges may cross from Wall 1 into Wall 2 (enforced mechanically by the workspace DAG gate), and `gift-tcb-core` has out-degree `0` (`E-TCB-OUT-DEGREE`).
- **Unified `T0–T3` Proof-Tier Partition**:
  - **`T0` (Wire-Constant & Structural Parity)**: Automated byte-for-byte parity between Rust TCB constants/opcodes/masks and Lean 4 definitions.
  - **`T1` (Abstract Formal Models)**: Mechanized Lean 4 specifications proving design consistency (does not claim Rust binary refinement).
  - **`T2` (Independent Artifact Verification & DST)**: Standalone Wall 2 `gift-verifier` (`GFC3-v1` + 4-gate microkernels) plus `UpqVm` differential and deterministic simulation suites.
  - **`T3` (Certified Compiler Refinement — Planned)**: Mechanical Rust-to-Lean extraction and translation validation from source semantics to emitted machine code; explicitly never conflated with `T1` or `T2`.

### 9.2 Intrinsic Boundary

- **Evidence Lattice**: `Trust ⊑ Dst ⊑ Proven` with monotone composition `ev(A ∘ B) = min(ev(A), ev(B))`. `Proven` requires an `AntiTautologyWitness` (`E-GFC3-MISSING-ANTI-TAUT`); upgrading evidence without an independent Wall 2 receipt is rejected (`E-VER-LAUNDER`, `E-VER-EVIDENCE-LAUNDERING`, `E-TCB-SELF-CERT`).
- **Wall 2 Hard SLOC & Bitmask Closure**: `gift-tcb-core <= 2,000` SLOC, `gift-verdict-mux <= 220` SLOC, `gift-verifier <= 400` SLOC, each `gift-mk-* <= 450` SLOC (measured post-`rustfmt`). `mk_mask` binds bits `0..12` (1 core + 12 microkernels) with `0xE000` reserved zero; `ext_mask` binds bits `0..3` with `0xFFF0` reserved zero (`E-MUX-EXT-MASK`).
- **Lean 4 3-Axiom Cap**: Only standard Lean kernel axioms (`propext`, `Classical.choice`, `Quot.sound`) are permitted across the formal suite; `sorry`, `admit`, custom `axiom`, `unsafe`, `partial`, and `native_decide` are forbidden and audited mechanically by `Audit/AxiomCheck.lean`.

## 10. Pillar 9: Runtime Security (6-Layer Defense Stack & `OsRuntime` Capability Bitmask)

### 10.1 Containing Boundary

Runtime security is partitioned into six strictly layered defense boundaries with zero circular trust:

| Layer | Boundary Scope | Primary Enforcement Mechanism |
| :--- | :--- | :--- |
| **L1 Lexical & Structural** | Source text ingestion | Single lexer SSOT, Bidi Trojan rejection (`E-LEX-BIDI`), zero `unsafe`/macros |
| **L2 Static Semantic** | Type, zone, taint & capability checking | `ZoneA/B/C`, `CapVec5`, `Untrusted<T>`, `Secret<T>`, `TenantCap` |
| **L3 Independent Admission** | Artifact & certificate verification | Wall 2 `gift-verifier` fail-closed `GFC3-v1` & microkernel mux |
| **L4 Constant-Time & Secret** | Secret execution & memory hygiene | `.text.gift_ct`, `SecretArena` zeroization, hardware DIT/DOITM (`E-CT-NO-HW-DIT`, `E-CT-INDIRECT-CALL`) |
| **L5 Capability-Gated Host** | Deterministic VM & Zone C runtime | `CapabilityGate::deny_all()`, Panic Firewall, `within` budgets, `TenantQuota` bulkheads |
| **L6 Supply-Chain & Audit** | Dependencies, traces & operations | BLAKE3 `gift.lock`, `GFTREC01` traces, signed OCI referrers, `std.reconcile` |

### 10.2 Intrinsic Boundary (`OsRuntime` Capability Bitmask)

The host runtime enforces deny-by-default authority via an orthogonal capability bitmask:
`AllowNet`, `AllowFs`, `AllowClock`, `AllowEnv`, `AllowSubproc`, `AllowFfi`, and `AllowAi`. Every host syscall inspects its exact required bit; undeclared package capabilities fail statically (`E-PKG-CAP-EXCEEDED`, `E-PKG-CAP-ESCAPE`), and ambient wall-clock usage inside deterministic deadlines or Wall 2 verifiers is unconditionally rejected (`E-TIME-WALL-IN-DEADLINE`, `E-VER-WALLCLOCK-BANNED`).

## 11. Pillar 10: Toolchain Split, Dual-Regulator Causal Quadruple & Diátaxis Documentation

### 11.1 Containing Boundary

- **3-Binary Toolchain Partition**:
  1. **`giftc`** (Wall 1): Compilation, checking, verification lowering, VM execution, formatting, linting, doc generation, Rust-0 ejection, polyglot bindgen, and LSP/MCP server.
  2. **`gift-verifier`** (Wall 2): Standalone, zero-dependency, fail-closed certificate and microkernel verifier.
  3. **`gift-ops`** (Wall 1 Day-2 Operations): Reproducible packaging, PITR/shred-replay gates, DLQ/halt resolution, and chaos replay orchestration.
- **Diátaxis 4-Quadrant Documentation Partition**: Every authored document belongs to exactly one quadrant — **Tutorials** (learning-oriented), **How-To Guides** (task-oriented), **Reference** (lookup-oriented, machine-derived where possible), or **Explanation** (understanding-oriented) — separated physically from auto-generated snapshots (`docs/generated/`) and historical archives (`docs/archive/`).

### 11.2 Intrinsic Boundary (Dual-Regulator Causal Quadruple)

Every compiler diagnostic, hidden optimization projection (Perceus reuse vs `CowFallback`, bitwidth narrowing, cold outlining), counterexample witness, MARCO MUS/MCS, and `decide` hole resolution emits one canonical **`gift.causal_quadruple.v1`** record:
`(ArtifactSpan [GFTSPAN1], ConstraintSet [MUS/MCS], EvidenceVerdict [Proven|Dst|Trust], MachinePatch [MachineApplicable|MaybeIncorrect])`.
Human CLI output, `--llm-compact`, OASIS SARIF 2.1.0, LSP `inlayHint`, and the 8 MCP 2.0 JSON-RPC tools are strictly projections of this single quadruple, guaranteeing zero divergence between human and AI developer views.
