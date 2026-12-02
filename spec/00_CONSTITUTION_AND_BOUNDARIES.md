> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/00_CONSTITUTION_AND_BOUNDARIES.md)

# 00 · Gift Core v1.0 Constitution, Three-Tier Boundaries & Unbreakable Hard Walls

| Metadata Field | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-00` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 Single Source of Truth, SSOT) |
| **Normative Status** | `Normative` (Highest-authority constitutional document; documents `01`–`09` and all machine contracts `MUST` maintain zero-drift conformance with this document) |
| **Normative Language** | The keywords `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Core Philosophy: Selective Control and Minimum Description Length

Gift Core v1.0 adopts **Selective Control** as its supreme design principle:

1. **Humans control intent; the compiler owns mechanical details**: Developers `MUST` declare only domain and safety intent that cannot be derived mechanically (domain data structures, state transitions, invariants `always`/`keep`/`never`, conservation laws, trust zones, and `port` boundaries). All mechanically derivable systems-engineering details (ownership and lifetime analysis, MVS-2A in-place reuse and copy-on-write, automatic machine bit-width and stable wire-tag synthesis, range and bounds proof erasure, cache-line struct layout, persisted continuation state-machine splitting, coordination barrier insertion, verification-condition generation, and solver orchestration) `MUST` be absorbed by the compiler and verification backend (see [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)).
2. **Minimum Description Length (MDL)**: Every syntactic or lexical construct in the surface language `MUST` satisfy the minimum description length constraint:
   $$\Delta L(G) + \Delta \sum_{p \in \mathcal{P}} L(p \mid G) < 0$$
   where $L(G)$ is the description length of the grammar and rule set, and $L(p \mid G)$ is the encoding length of typical programs under that grammar. Any extension introduced solely as local syntactic sugar that increases lexical entropy or breaks single-pass deterministic `LL(1)` parsing `MUST NOT` enter the core language.
3. **Zero Neural Networks Inside the Compiler (`zero_ai_inside_compiler = true`)**: The compiler frontend, type/effect inference, IR, solvers, optimizers, backends, and Wall 2 `MUST NOT` contain any neural-network weights or probabilistic samplers. External AI/LLM agents are strictly isolated in `Wall 0`, interacting solely through `giftc mcp` and grammar masks, and are subject to zero-trust re-verification by Wall 2.
4. **Zero Implicit Control Tax**: Within the core deterministic domain ($Z_A$) and controlled orchestration domain ($Z_B$), the language `MUST NOT` require developers to hand-annotate lifetime parameters, async function coloring, or procedural-macro boilerplate. Every low-level mechanism absorbed by the compiler `MUST` obey Section 7 ("Observability Symmetry Law"), remaining completely projectable, auditable, and gateable.

## 2. The 4+1 Orthogonal Mother Algebra: $\lambda_{\text{GUA}}$

Gift Core v1.0 rejects assembling language semantics out of ad-hoc feature patches. After deterministic desugaring, the entire 21-word surface syntax `MUST` reduce to the minimal closed mother algebra $\lambda_{\text{GUA}}$ (Gift Unified Algebra), composed of **4 orthogonal computational dimensions + 1 world-boundary algebra**:

| Dimension | Algebra Name | Mathematical Structure | Legacy Patches Unified & Replaced |
| :--- | :--- | :--- | :--- |
| **D1** | Data & Refinement Algebra | Product/sum ADTs + cardinality/multiplicity semiring + decidable refinement predicate lattice (`QF_IDL` / packed Octagon / `EUF` / 2-Rule ADT / physical `unit` dimensional algebra) | Fragmented null checks, ad-hoc array bounds patches, unitless numeric mixing |
| **D2** | Resource, Ownership & Cost Algebra | Mutable Value Semantics (MVS-2A) + monotonic Perceus in-place reuse + strict linear resources ($\Box_1$) and zero-`Pin` `BufLease` + static cost bounds (`within` / AARA) | Manual lifetime annotations, runtime GC pauses, `Pin` self-referential complexity, uncontrolled resource leaks |
| **D3** | Effects, Failure & Concurrency Algebra | First-class `port` effect rows + four-state outcome algebra (`Outcome4`: `OK`/`FAIL`/`CANCEL`/`HALT`) + 5-axis suspension-safety negative capability lattice (Tier 2 `profile-distributed-ops` attaches CALM and Timed Affine MPST) | Async function coloring, implicit exception escape, state tearing across suspension points, untimed distributed deadlocks |
| **D4** | Contracts, Evidence & Evolution Algebra | `always`/`keep`/`never`/`check` contracts + anti-laundering evidence lattice (`Proven > Dst > Trust`) + `#N` permanent wire tags and `#k: _` tombstone evolution laws | Comment-only doc contracts, unverifiable test assertions, downtime schema migrations |
| **+1** | World & Trust-Zone Boundary Algebra | Four-element `ZoneTag` lattice ($Z_A \le_{\text{dep}} Z_B \le_{\text{dep}} Z_{C\text{-Safe}} \le_{\text{dep}} Z_{C\text{-UnsafeFFI}}$ dependency projection, 4D product antichain $\mathcal{L}_{\text{Zone}}$, and `PolyZone` parametric polymorphism) + five semantic anti-slippage gates (`GATE-Z1`–`GATE-Z5`) + `Untrusted<T>` + `Secret<T>` + three-state external side-effect reconciliation boundary | Implicit unsafe FFI trust bleed, plaintext secret log leakage, silent network-retry double-charging |

The compilation and verification pipeline of $\lambda_{\text{GUA}}$ follows a unidirectional semantics-preserving chain:

$$\text{21-Word LL(1) Surface} \xrightarrow{\text{desugar}} \text{GPQ-SSA } (\lambda_{\text{GUA}}) \xrightarrow{\text{Wall 1 (0 TCB)}} \begin{cases} \text{GFC3-v1 Raw Cert} \xrightarrow{\text{Wall 2 (4-Tier Microkernel)}} \text{ProfileVerdict} \\ \text{0-rustc Direct-IR Backends (6 Lanes)} \end{cases}$$

## 3. Tier 0 / Tier 1 / Tier 2 Governance Redlines and the 12+4 Learning-Curve Budget

To prevent vocabulary bloat and semantic rot as the ecosystem evolves, Gift Core v1.0 enforces a strict three-tier governance architecture:

### 3.1 Three-Tier Governance Redlines

| Tier | Scope of Authority | Evolution & Change Redlines (RFC 2119) |
| :--- | :--- | :--- |
| **Tier 0 · Immutable Core Language** | Frozen 21-word grammar (17 global + 2 contextual + 2 loop-only), $\lambda_{\text{GUA}}$ core calculus, four-element `ZoneTag` isolation and `GATE-Z1`–`GATE-Z5` gate laws, 5-axis negative capability lattice, 16B `UpqNode`, 5 pure-value `by` protocols (`Eq, Ord, Hash, Debug, Codec`), 4 permanently frozen binary ABI seams (`ABI-S1`–`ABI-S4`), `gift-tcb-core` (`<= 2,000 SLOC`) | Throughout the v1.x cycle, `MUST NOT` break backward compatibility or add any lexical keyword; the human learning-curve budget is strictly locked at **12 core concepts + 4 boundary concepts = 16 learning concepts** |
| **Tier 1 · Standard Library & Engineering Toolchain** | Commercially free `std.*` wheel wrappers (`< 3,000 LOC` infrastructure glue), `gift fmt`/`doc`/`lint`/`test`/`fix`/`lsp`/`pkg`, Salsa 2022 incremental engine, 12 independent domain microkernels + `gift-verdict-mux`, `GFCAS2-Pkg`/`Build` | New capabilities `MUST` be delivered first as library types, `port` signatures, or built-in `by` protocols; `MUST NOT` introduce `@` attributes, `;`, macro systems, `build.rs`, or a `rustc` primary-path dependency |
| **Tier 2 · 6 Orthogonal Vertical Extension Profiles** | `profile-embedded` (`port Mmio` + RTIC/SRP), `profile-compute` (VLA-SIMD + GPU SPIR-V/WGSL), `profile-hw-isolation` (`MPK+Seccomp` / `CHERI`), `profile-distributed-ops` (`EpochLens` hot upgrade + `Wasm-Det` cold drain), `profile-superopt-fuzz` (offline `egglog` + `GpqCovPass`/`LibAFL`), `profile-crypto-ct` (`Direct CT` + `Wall 2C v2`) | `MUST` attach exclusively via the frozen `ABI-S1`–`ABI-S4` binary seams and on-demand pluggable microkernels; `MUST NOT` pollute Tier 0 syntax, semantics, or the default TCB, and `MUST` comply with the open-source license allowlist |

> **Naming Disambiguation**: `Tier 0/1/2` in this section refers exclusively to **language evolution governance tiers**. Wall 1 solver tiers (`Solver Tier 1–3`) and Wall 2 microkernel tiers (`TCB Tier 0–3`) in Spec `06`, as well as FFI isolation tiers in Spec `08`, always carry explicit prefixes and are never conflated. Frozen binary core extension seams use the dedicated namespace **`ABI-S1`–`ABI-S4`**, and semantic anti-slippage isolation gates use **`GATE-Z1`–`GATE-Z5`**, permanently eliminating historical `S1`–`S4` vs. `S1`–`S5` naming collisions.

### 3.2 The 12+4 Human Learning-Curve Concept Budget and 21-Word Frozen Vocabulary

To avoid conflating "learning concept count" with "lexical keyword count," this constitution separates two independent hard budgets:

1. **12+4 = 16 Learning-Curve Concept Budget**:
   - **12 Core Programming Concepts**: module imports and bindings (`bind`), algebraic types and wire evolution (`type`/`#N`), functions and pipelines (`fn`/`|>`), pattern matching and conditionals (`when`/`else`/`match`), bounded iteration and early exit (`for`/`in`/`break`/`continue`), value semantics and in-place reuse (MVS-2A), errors and four-state outcomes (`?`/`??`/`Outcome4`), explicit fixed-width arithmetic and `unit` dimensions, first-class effect interfaces (`port`), closed protocol derivation (`by`), generics and call-site `.<T>`, structured concurrency and zero-`Pin` async.
   - **4 Boundary & Verification Concepts**: Three-Zone selective isolation (`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI` + `PolyZone`), intent contracts (`always`/`keep`/`never`/`check`), resource/time budget scopes (`within`), and unresolved decision holes (`decide`).
2. **Frozen 21-Word Lexical Vocabulary (see `01_LEXER_GRAMMAR_21WORD_AND_FMT.md`)**:
   - **17 Global Reserved Keywords**: `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within`.
   - **2 Contextual Keywords**: `in`, `by`.
   - **2 Loop-Only Keywords**: `break`, `continue`.
   - **Permanent Zero Surface Debt**: 0 `@`, 0 `;`, 0 `/* */` (`//`/`///`/`//!` only), 0 `?.`, 0 `unsafe`, 0 `defer`, 0 `var`/`let`/`mut`, 0 `spec`/`forbid`, 0 `use`/`pub`/`mod`/`export`, 0 `as`/`round`, 0 `usize`/`isize`, 0 macro systems, 0 wildcard imports `*`.

## 4. Four-Element `ZoneTag` Lattice, Zone C Dual-Subdomain Split, and Dual-Namespace Seam Constitution

### 4.1 Two Orthogonal Orders: Dependency Projection ($\le_{\text{dep}}$) and 4D Product Antichain ($\mathcal{L}_{\text{Zone}}$)

Gift Core v1.0 strictly separates **call-dependency projection** from the **4D security-privilege antichain**, forbidding any unsubscripted one-dimensional symbol that conflates computational expressiveness with privilege escalation:

1. **Call-Dependency & Computational Expressiveness Projection ($\le_{\text{dep}}$)**:
   $$Z_A \le_{\text{dep}} Z_B \le_{\text{dep}} Z_{C\text{-Safe}} \le_{\text{dep}} Z_{C\text{-UnsafeFFI}}$$
   Direct non-`port` calls `MUST` satisfy $\text{callee} \le_{\text{dep}} \text{caller}$; cross-zone calls $Z_B \to Z_C$ `MUST` pass exclusively through explicitly declared `port` effects and `ZoneBridge` boundaries.
2. **4D Product Lattice Three-Element Antichain ($\mathcal{L}_{\text{Zone}}$)**: In the four-dimensional product partial order $\mathcal{L}_{\text{Zone}} = (\text{Compute} \times \text{Sovereignty} \times \text{Verification} \times \text{BlastRadius})$, the three logical execution zones $(Z_A, Z_B, Z_C)$ form a **pairwise-incomparable three-element antichain**. While computational expressiveness satisfies $Z_A \prec_{\text{comp}} Z_B \prec_{\text{comp}} Z_C$, sovereign capability ownership (`linear Cap`), static verification assurance (`EvidenceLevel`), and irreversible blast-radius containment strictly reverse to $Z_C \prec Z_B \prec Z_A$. Thus $Z_C$ is never a "higher-privilege zone," but a "zero-sovereignty quarantined perimeter zone."
3. **Four-Element `ZoneTag` Encoding and `PolyZone` Parametric Polymorphism**: The 2-bit `ZoneTag` in `UpqNode` is strictly defined as `{ZoneA = 0b00, ZoneB = 0b01, ZoneC = 0b10, PolyZone = 0b11}`:
   - **`PolyZone` (Parametric Zone Polymorphism $\alpha_z$)**: Permitted only before monomorphization (`PreMono` stage) for zone-polymorphic pure helpers and container combinators. Its function body `MUST` satisfy the strictest concrete $Z_A$ constraints (total, side-effect-free, `forbid_cow_clone = true`, restricted to `NoUnwind` or `TypedErr`), and may invoke only parameter callbacks bound to zone variable $\alpha_z$. After monomorphization (`PostMono`, backend emission, and Wall 2 checking), any residual `PolyZone` node or signature `MUST` fail closed with `E-ZONE-BOUNDARY`.
   - **Physical Zone C Dual-Subdomain Split (`ZoneC-Safe` vs. `ZoneC-UnsafeFFI`)**: In ejected workspaces and security audits, logical `ZoneC` splits physically into two orthogonal subdomains: **`ZoneC-Safe`** (`host_runtime`, enforcing `#![forbid(unsafe_code)]`, hosting pure safe host adapters and runtime glue) and **`ZoneC-UnsafeFFI`** (optional `host_ffi_quarantine`, enforcing `#![deny(unsafe_code)]` + `#![forbid(unsafe_op_in_unsafe_fn)]` + per-block `// SAFETY:` proofs, isolating `extern "C"`, assembly, `PtrInt`, and low-level hardware FFI).

| Logical Zone / Subdomain | Ejected Crate | `UpqNode` `ZoneTag` | Termination & Resource Bounds | `forbid_cow_clone` & Memory | Legal `UnwindTier` | Concurrency & `unsafe` Policy | Default Evidence Gate |
| :--- | :--- | :---: | :--- | :--- | :--- | :--- | :--- |
| **Zone A ($Z_A$)** | `core_domain` | `ZoneA (0b00)` | `MUST` be total, well-founded terminating, static stack bound, zero implicit heap alloc | **Mandatory `true`** (all `NoUnwind` and `TypedErr` $Z_A$ functions; default `never: CowClone` / `within CowClone(0) { ... }`) | `NoUnwind` (default), `TypedErr` | Octagon `Disjoint Fork-Join` & fixed binary-tree float reduction; no raw atomics; `#![forbid(unsafe_code)]` | `Proven` (fail-closed under `--strict`) |
| **Zone B ($Z_B$)** | `app_workflow` | `ZoneB (0b01)` | Bounded loops & `Persisted` continuations allowed; finite `within` budget required | Default `false` (observable `CowFallback` projection; block-level `within CowClone(0) { ... }` opt-in) | `NoUnwind`, `TypedErr` (default), `BoundedAbort` | `port Atomic` allowed (`{Acquire, Release, AcqRel, SeqCst}` only; no `Consume` / raw `Relaxed` sync); `#![forbid(unsafe_code)]` | `Proven` or coverage-gated `Dst` |
| **Zone C-Safe ($Z_{C\text{-Safe}}$)** | `host_runtime` | `ZoneC (0b10)` (`!has_ffi`) | No static termination guarantee; relies on watchdogs, timeouts, and fault fences | Default `false` (safe Rust host containers and buffers) | `NoUnwind`, `TypedErr`, `BoundedAbort`, `HostPanic` (Panic Firewall only) | Safe OS adapters; cross-boundary returns `MUST` pass taint wrapping and Panic Firewall; `#![forbid(unsafe_code)]` | Always `Trust` |
| **Zone C-UnsafeFFI ($Z_{C\text{-UnsafeFFI}}$)** | `host_ffi_quarantine` (generated on demand) | `ZoneC (0b10)` (`has_ffi`) | No static termination guarantee; `RLBox`/`Wasm-Det` or hardware sandbox isolation | `PtrInt` allowed (`E-ZONE-PTRINT-FORBIDDEN` restricts to $Z_C$ only) and raw buffers (strictly inside `port`) | Full set (unwinding across `extern "C"` strictly forbidden; truncated or sandbox-isolated) | Low-level FFI/drivers/native primitives; `#![deny(unsafe_code)]` + `#![forbid(unsafe_op_in_unsafe_fn)]` | Always `Trust` + sandbox |
| **PolyZone ($\alpha_z$)** | *(eliminated by monomorphization)* | `PolyZone (0b11)` (`PreMono` only) | Body `MUST` satisfy $Z_A$ totality constraints | **Mandatory `true`** (same as $Z_A$) | `NoUnwind`, `TypedErr` | May call only $Z_A$ / `PolyZone` or parametric callbacks; residual `PostMono` emits `E-ZONE-BOUNDARY` | Inherited from target instantiation zone |

**Cross-Zone Unidirectional Dependency & Boundary Iron Laws**:
- Permitted call directions: $Z_C$ and $Z_B$ `MAY` call $Z_A$ directly; $Z_B$ `MAY` call $Z_C$ through explicitly declared `port` contracts; any zone `MAY` call `PolyZone` functions prior to monomorphization.
- Forbidden call directions: $Z_A$ (and `PolyZone` bodies) `MUST NOT` directly depend on, invoke, or implicitly capture any $Z_B$ or $Z_C$ effect (including `TestOnly !ZoneA` and `PtrInt !ZoneA`; violations emit `E-ZONE-BOUNDARY` / `E-ZONE-CAPTURE-VIOLATION`).
- Secret Non-Interference Law: Data marked `Secret<T>` `MUST NOT` flow into logs, standard backends, or persisted snapshots, `MUST` undergo non-elidable zeroization (`zeroize`) on drop, and is strictly governed by routing redline `R-01`.

### 4.2 Dual Orthogonal Seam Registries: Frozen Binary ABI Seams (`ABI-S1`–`ABI-S4`) and Semantic Anti-Slippage Gates (`GATE-Z1`–`GATE-Z5`)

To eliminate historical collisions between the 4 binary ABI seams and 5 semantic anti-slippage gates sharing `S1`–`S5` prefixes, this constitution permanently establishes two strictly disjoint registries:

| Binary Seam ID | Frozen Struct / Opcode | Size & Alignment | Constitutional Role & Intrinsic Invariants |
| :--- | :--- | :--- | :--- |
| **`ABI-S1`** | `GFPORT1` | `96 B`, `align = 8` | Unified cross-zone `port` invocation envelope carrying 24B `Outcome4` (`OK`/`FAIL`/`CANCEL`/`HALT`) and `GFCBOR1` payload, subsuming `GFABI1` host bridge frames (no redundant 5th binary ABI seam) |
| **`ABI-S2`** | `BudgetEntryV1` | `24 B`, `align = 8` | Monotonic resource budget accounting entry; `HARD_LIMIT` and `SOFT_TELEMETRY_ONLY` flags are strictly mutually exclusive, and `EXT_CUSTOM <==> (resource_kind >= 0x8000)` |
| **`ABI-S3`** | `GFC3-v1 Raw EXT_CALL` | Opcode `0b110` (slots `0..=15`) | Wall 2 read-only extension verification dispatch slot; consumes deterministic `fuel` internally and cannot bypass the main certificate commitment |
| **`ABI-S4`** | `UpqViewV1` | `208 B`, `align = 8` | Read-only zero-copy 10-segment GPQ-SSA view enforcing exact element strides and non-null pointer validity across all 10 segments |

| Semantic Gate ID | Gate Name | Mandatory Enforcement Boundary (RFC 2119) |
| :--- | :--- | :--- |
| **`GATE-Z1`** | Untrusted Return Havoc | Any value returning from $Z_C$ to $Z_B$/$Z_A$ is treated as an unconstrained arbitrary value in the abstract domain until explicitly validated |
| **`GATE-Z2`** | Taint Ingress (`Untrusted<T>`) | All external data flowing from $Z_C$ into $Z_B$/$Z_A$ `MUST` be wrapped in `Untrusted<T>` and unwrapped only after explicit parsing and policy validation |
| **`GATE-Z3`** | Zero-Sovereignty Linear Capability (`linear Cap` / `Proposal`) | $Z_A$ linear capability tokens carry negative capabilities `!ZoneB` and `!ZoneC`; $Z_B$/$Z_C$ may only submit pure-value `Proposal`s and can never hold or forge sovereign tokens |
| **`GATE-Z4`** | Read-Only Zero-Copy View (`FrozenView<T>`) | Read-only data shared from $Z_A \to Z_B$/$Z_C$ `MUST` pass through second-class non-escaping `FrozenView<T>` (`!Escape`, `!Mutate`) and cannot escape to the heap or persisted continuations |
| **`GATE-Z5`** | One-Way Contract Ratchet (`gift.contract.lock`) | Silently downgrading a $Z_A$ static `always`/`keep`/`never` obligation into a $Z_B$ runtime check without explicit signed approval is forbidden |

## 5. 100% Commercially Free Open-Source License Allowlist

Gift Core v1.0 enforces a **Deny-by-Default** license allowlist and mandates a **0-`rustc` primary compilation path**:

1. **Permitted License Allowlist**: `MIT`, `Apache-2.0` (including `Apache-2.0 WITH LLVM-exception`), `BSD-3-Clause` (and more permissive explicitly registered licenses `BSD-2-Clause`, `ISC`, `Zlib`), `MPL-2.0` (file-level weak copyleft; release bundles `MUST` include source disclosure manifests), and **`Unicode-3.0`** (strictly for Unicode data tables and ICU4X standard library components).
2. **Zero-Tolerance Denylist**: `MUST NOT` introduce any `GPL-*`, `AGPL-*`, `SSPL`, `BSL`, non-commercial (`CC-BY-NC-*`), or restricted certified components such as CompCert.
3. **Out-of-Process Isolation & Mandatory CI Gate**: Official releases and static/dynamic link dependency trees `MUST` match the allowlist 100%. Optional offline CI black-box audit tools (such as `BINSEC/Rel` in Spec `06` §5) `MUST NOT` enter the source tree, build dependencies, or release bundles; CI pipelines `MUST` run SPDX dependency-tree scans and block non-compliant transitive dependencies.

## 6. Proof-Tier Honesty Law and Evidence Lattice

### 6.1 Three-Tier Proof Honesty Hierarchy (`L1` / `L2` / `L3`)

| Tier | Definition | Object Proved | Honesty Disclosure Obligation (RFC 2119) |
| :--- | :--- | :--- | :--- |
| **L1 · Abstract Model Proofs** | Zero-`sorry` mechanized Lean 4 proofs of $\lambda_{\text{GUA}}$ abstract semantics, type soundness, isolation laws, and Pareto boundaries | Logical consistency of the language design | `MUST` explicitly disclose Model-Code Drift: L1 does not imply bug-free compiler implementation code |
| **L2 · Build-Time Exported VC & Independent Checking** | Wall 1 exports verification conditions and `GFC3-v1 Raw` certificates from real IR, independently verified by 4-tier microkernel Wall 2 (`gift-tcb-core <= 2,000 SLOC`); `L2.5` further covers source-level Aeneas/Lean 4 extraction proofs of `gift-tcb-core` | Specific user programs satisfy their declared contracts | `MUST` disclose that verification covers declared contracts only and depends on Wall 2 and backend codegen correctness |
| **L3 · Certified Refinement & Translation Validation** | Mechanized refinement or per-compilation translation validation from core IR semantics to target machine code or bytecode | Semantics preservation of compiler backend translation | Until full mechanized coverage of target backends is achieved, L1 or L2/L2.5 results `MUST NOT` be claimed as L3 |

### 6.2 Evidence Lattice and Anti-Laundering Law

Verification assurance forms a strict total-order lattice:

$$\text{Proven} > \text{Dst} > \text{Trust}$$

- **Compositional Infimum Law**: For any dependency composition $A \circ B$, the effective evidence level `MUST` satisfy $\text{ev}(A \circ B) = \min(\text{ev}(A), \text{ev}(B))$.
- **Anti-Tautology Gate**: `Proven`-level contracts verified by Wall 2 `MUST` include an `AntiTautologyWitness` to prevent vacuous or tautological contracts from passing.
- **No Proof Laundering**: Any path invoking `Trust` or `Dst` `MUST NOT` be promoted to `Proven` via wrapper functions or `gift-verdict-mux` (violations emit `E-VER-LAUNDER`).

## 7. Observability Symmetry Law

Every automated mechanism hidden from developers by the compiler or runtime under Selective Control `MUST` expose a deterministic observable projection mapped precisely to source locations via `GFTSPAN1` (CLI / LSP / SARIF 2.1.0), and `MUST` support promoting unintended degradations to compile-time errors under `--strict`:

| Compiler-Hidden Mechanism | Default Automated Behavior | Mandatory Deterministic Projection View | Strict-Mode Gating Capability |
| :--- | :--- | :--- | :--- |
| **MVS-2A In-Place Reuse & Copy-on-Write** | Overwrites in place after static uniqueness proof; degrades to `CowFallback` when shared | Per-expression `ReuseHit` / `CowFallback` annotations with estimated copy bytes | $Z_A$ and `PolyZone` default to `never: CowClone`, enforcing compile-time hard rejection |
| **Integer Ranges, Bit-Width Synthesis & Proof Erasure** | `VerifiedRange` exact `i128` interval proofs (`crates/gift-verify/src/range_cert.rs`) and automatic width/wire-tag synthesis (`crates/gift-ir/src/repr_synth.rs`) elide redundant overflow and bounds checks | Per-arithmetic-node derived interval `[lo, hi]`, synthesized width, and residual `ArithFault` check sites | Supports asserting zero runtime overflow checks |
| **Persisted Continuations & Suspension Frame Splitting** | Lowers long-running orchestration functions into serializable `GSP2` / `GFCPS1` (`crates/gift-codegen/src/persisted_cps_emit.rs`) zero-heap state machines with Axiom A2 cross-epoch migration lenses | Projects all suspension points, 5-axis negative capability check results, and per-frame byte ceilings | Fails compilation on `Persisted` violation or suspension-frame overflow |
| **CALM Coordination-Free & Timed Affine Sessions (Tier 2)** | Attached via Tier 2 `profile-distributed-ops`: monotone ACI ops run lock-free, non-monotone regions insert sync barriers; Timed Affine MPST guards sessions | Projects coordination-free zones vs. barrier cut points and timeout orphan-cleanup frames | Supports forbidding implicit cross-region sync barriers on hot paths |
| **Solver Budgets & MUS Diagnostics** | Automatically dispatches to Tier 1/2 solvers under deterministic `Op-Count`/`rlimit` bounds | Projects narrowing bounds; on failure emits `QuickXplain`/`MARCO` MUS (`max_mus=3`) | Budget exhaustion under `--strict` `MUST` fail closed |
| **Taint, Secrets & Capability Budgets** | Tracks `Untrusted<T>`, `Secret<T>`, and `EffectManifest` attenuation | Projects cross-$Z_C \leftrightarrow Z_B \leftrightarrow Z_A$ audit graphs and unauthorized `port` edges | Blocks unvalidated unwrapping, secret routing violations, and capability escalation |

## 8. 8 Layers × 4 Evaluation Domains = 32-Cell Completeness Matrix Summary

| Architecture Layer | A1 · Syntax & Static Semantics | A2 · Formal Verification & Evidence | A3 · Runtime, Cost & Determinism | A4 · Toolchain, Observability & Governance |
| :--- | :--- | :--- | :--- | :--- |
| **L0 · Lexer & Surface Grammar** | 21-word (`17+2+2`) strict `LL(1)`, 0 `@`/`;`/`/* */`, 18-level Pratt & ASI Mealy | Mechanical 0-conflict LL(1) verification | SWAR 8B single-pass parsing, `Vec<ParseEvent>` dual-sink frontend | `rowan` lossless `gift fmt` (Triple-Gate), `gift doc`, `gift lint` |
| **L1 · Mother Algebra & Type System** | $\mathbf{JPI}_5$ 5D principal inference, complete variance table, 7 module subgraphs, `GFI2-GUA` | RFC 2451 coherence, zero user specialization, 5-axis negative capability lattice | No `usize`/`isize`, `ArithFault 0x0010..0x0015`, `CORE-MATH` | `TypeDesc` const-folded reflection, SARIF 2.1.0 diagnostics |
| **L2 · Memory & Linear Resources** | MVS-2A, tri-state `rc_word`, `FrozenView<T>`, `Tier L-Strict/Iso/Adj` | Place Trie `(I_may, U_may)` × Brandner 64-Loan NLL | Deterministic LIFO, `perceus_free_shell`, `SuppressedCleanupRing<4>` | Per-line `ReuseHit`/`CowFallback` LSP projection, `never: CowClone` |
| **L3 · Concurrency & Completion I/O** | Zero-`Pin` linear `BufLease<S, N>`, `Disjoint Fork-Join`, `port Atomic` | Octagon disjointness proofs, no raw atomics in Zone A & fixed binary-tree reduction | `OrphanDmaTable` terminal-CQE reclamation, cache-line alignment, `PCT-d` | Concurrency barrier projection, false-sharing warning `W-MEM-FALSE-SHARING` |
| **L4 · Persisted Continuations & Evolution** | `#N` permanent tags & `#k: _` tombstones, `GFCBOR1`, `GSP2`, `GFTREC01` | `gift compat-check`, atomic CAS `EpochLens`, no `code_epoch` in `IdempotencyKey` | `Wasm-Det` on-demand cold drain, `GFCBOR1` 1B ZST `0xF6` anti-amplification | Flight-recorder replay, `ddmin_dst` auto-dump `*.gftr` |
| **L5 · Three-Zone & FFI Isolation** | Four-element `ZoneTag` (`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI`/`PolyZone`), `PtrInt` quad-negative caps, unique `Secret<T>` `by Debug` | `GATE-Z1`–`GATE-Z5` anti-slippage gates, `R-01` routing redline, `pc_secret` persistence ban, `.expose_scoped` Rank-2 `!CPS` | `RLBox`/`Wasm-Det` default isolation, `MPK+Seccomp`/`CHERI`, Panic Firewall | `GFCAS2-Pkg` 4-tuple `BLAKE3`, zero-exec `EffectManifest` attenuation |
| **L6 · IR, Backends & Wall 2** | 16B `UpqNode`, `GFABI1` 24B `Outcome4`, 4 frozen binary seams `ABI-S1`–`ABI-S4` | 4-tier pluggable microkernel Wall 2 (`gift-tcb-core <= 2,000 SLOC`), zero-cycle depth = 2 | 0-`rustc` 6 backends, `R-01..04`, 3 fusion engines, `CausalFrame-M64` | Pre/post-strip `.text` bit-equality gate, 6-way cross-arch DDC |
| **L7 · Engineering Scale & Compliance** | Dual-wall acyclic workspace topology, 3-binary split, orthogonal test discovery | 64-vector red-team matrix, `L2.5→L3` Aeneas/Lean 4 extraction certification | 1M-LOC Salsa 2022, `fst` + 64B `IdentBloom`, `<3,000 LOC` glue | SPDX commercial allowlist gate, 4 P2 empirical calibration items |

## 9. 8 Unbreakable Mathematical and Physical Hard Walls

1. **Hard Wall 1 — Halting Problem, Rice's Theorem & Hilbert's Tenth Problem (`QF_NIA` Undecidability)**: $Z_A$ restricts to a well-founded core and decidable theories; the entire pipeline enforces deterministic `Op-Count`/`rlimit` budgets with zero wall-clock timeouts and fails closed under `--strict`.
2. **Hard Wall 2 — Spec-to-Intent Gap**: Enforces `AntiTautologyWitness`, `QuickXplain`/`MARCO` MUS (`max_mus=3`), and `port Sim`/`Prop`/`Fuzz` shrinking regressions.
3. **Hard Wall 3 — Undecidability of Static Alias Analysis (Landi / Ramalingam)**: Adopts MVS-2A + uniqueness lattice $\mathcal{U}$ + deep-uniqueness zero-promotion law; `Zone A` and `PolyZone` default to `never: CowClone`.
4. **Hard Wall 4 — Distributed Consistency & Async Fault-Tolerance Limits (CAP / FLP / Tier 2 CALM)**: Separates monotone coordination-free regions from explicit barriers in Tier 2 `profile-distributed-ops`, paired with finite `within` budgets.
5. **Hard Wall 5 — Impossibility of Exactly-Once Delivery on Unreliable Networks (Two Generals)**: Mandates idempotency keys (strictly forbidding `code_epoch`) + reconciliation / fail-closed halt on ambiguous in-flight timeouts.
6. **Hard Wall 6 — External World Oracles & Physical State Drift**: Enforces `Untrusted<T>` boundary validation, `GFTREC01` shadow replay, and periodic reconciliation.
7. **Hard Wall 7 — Hardware Faults, Microarchitectural Side Channels & Trusting Trust**: Minimal zero-dependency `gift-tcb-core`, `Wall 2C v2` constant-time gates, and 6-way cross-architecture DDC.
8. **Hard Wall 8 — Physical Thermodynamics, Information Theory & Finite Resource Limits**: Static stack ceilings, explicit fallible `TryAlloc`, bounded queues, and lossless `SIGTERM` dual-ring shutdown.

## 10. 8 Deliberately Locked Pareto Trade-Offs

| ID | Deliberately Chosen Advantage | Deliberately Accepted Cost | Engineering Rationale & Compensation |
| :--- | :--- | :--- | :--- |
| **PT-01** | **Frozen 21-word `LL(1)` surface & 12+4 learning budget** | General macro systems, proc-macros, `@` attribute soup, implicit overloading | Minimizes human and AI cognitive/parsing entropy; compensated by $\lambda_{\text{GUA}}$, 5 pure-value `by` protocols, and pure `Wasm-Det` generators |
| **PT-02** | **MVS-2A automatic memory inference & zero-`Pin` linear async** | Manual lifetime annotations and raw pointers in $Z_A$/$Z_B$ | Eliminates lifetime mental tax and self-referential state-machine complexity; `ReuseHit`/`CowFallback` projection, `never: CowClone`, and `BufLease` preserve bare-metal performance |
| **PT-03** | **End-to-end deterministic arithmetic, floats & `Op-Count`/`rlimit`** | Shortcuts relying on host `libm`, pointer-width `usize`, or wall-clock timeouts | Guarantees bit-exact `x86_64`/`ARM64`/`RV64`/`Wasm` parity and jitter-free verification via `CORE-MATH` and `ArithFault` from v0.1 |
| **PT-04** | **Dual-wall physical isolation & 4-tier pluggable microkernel Wall 2** | Monolithic compile-and-verify with zero serialization overhead | Accepts `GFC3-v1 Raw` encoding cost in exchange for a `~1,480 SLOC` (`<= 2,000`) zero-dependency core TCB and depth-2 zero-circular-trust chain |
| **PT-05** | **0-`rustc` 6-backend Direct-IR & Three-Zone hard isolation** | Reusing `rustc` codegen or frictionless raw C calls | Eliminates host-compiler coupling and FFI memory corruption; achieves optimal TCO via `<3,000 LOC` Wheel-First glue and default `RLBox`/`Wasm-Det` isolation |
| **PT-06** | **100% commercially free open-source license allowlist** | Static linking of GPL/AGPL components or restricted certified toolchains | Accepts modest in-house/out-of-process bridge effort to guarantee zero copyleft contagion for commercial and open-source adopters |
| **PT-07** | **Rank-1 zero-specialization & static monomorphization ceilings** | Higher-kinded types (HKT/GAT/Rank-N) and user specialization | Secures unique $\mathbf{JPI}_5$ principal inference, global coherence, and bounded monomorphization size (`Class 1` protocol hard limits vs. `Class 2` `gift.toml [limits.*]` configurable budgets) |
| **PT-08** | **`SIGTERM` `LEAK_ON_EXIT` & hardware `DIT` Fail-Closed** | Running ordinary global destructors at exit / silently running crypto on legacy CPUs without DIT | Secures deterministic shutdown tail latency (`SecretArena` permanently immune: zeroize first, then `_exit(0)`) and zero side-channel compromise |

## 11. Ten-Industry Zero-Keyword Coverage Constitution (`docs/domains/D01..D10`)

Gift Core v1.0 enforces a **Zero Surface-Bloat Coverage Iron Law** across global industrial software domains: the following 10 mutually exclusive and collectively exhaustive (MECE) vertical domain architecture specifications (archived under `docs/domains/D01..D10`) `MUST` be expressed 100% using the frozen Tier 0 21-word syntax, Tier 1 standard libraries and domain `port` contracts, and Tier 2 orthogonal profiles. No domain extension `MAY` add a global keyword (`+0` keywords), nor add domain-specific logic or external dependencies to Wall 2 TCB (`gift-tcb-core`, `gift-verdict-mux`, and the 12 `gift-mk-*` microkernels; `+0` Wall 2 SLOC bloat).

| Domain ID | Industrial Domain Scope | Zone A / B / C Core Primitive Mapping | Wall 2 Proof Reduction Path |
| :--- | :--- | :--- | :--- |
| **`D01`** | Finance, Payments, Clearing, Treasury & Double-Entry Accounting | `std.decimal`/`Dec128` conservation, `Outcome4`, `PersistedCPS`, `std.tx`/`std.outbox`/`std.reconcile`, CALM escrow sharding | `FARKAS_I256` + `RES_CONS` + `ANTI_TAUT` + `gift-mk-memir` + `gift-mk-crypto-ct` |
| **`D02`** | Distributed Consensus, Database Storage Engines & Stream Processing | Deterministic state machines, WAL/snapshots `GSP2`, CALM monotone sharding, Timed Affine MPST, linear `BufLease` I/O | `gift-tcb-core` + `gift-mk-memir` + `gift-mk-epoch-lens` + `PCT-d` `Dst` |
| **`D03`** | Cryptography, Identity, Zero-Trust Security & Privacy Computing | `Secret<T>` non-interference, `std.crypto` `.text.gift_ct`, `std.auth` capability proofs, `Untrusted<T>` boundary validation | `gift-mk-crypto-ct` (`Wall 2C v2` `G-CT-1..4`) + `gift-mk-mpk-x86` |
| **`D04`** | Embedded Systems, Real-Time Control, Robotics & Cyber-Physical Safety | `unit` physical dimensions, `within` static stack/fuel bounds, `profile-embedded` (`port Mmio` + RTIC/SRP), heap-free `ZoneA` | `gift-mk-mmio-svd` + `gift-mk-rtic-srp` + `gift-mk-mach-{rv64,a64}` |
| **`D05`** | Cloud-Native Infrastructure, Network Stacks, Gateways & Service Mesh | Zero-copy byte parsing, linear `BufLease` completion network I/O, `std.ratelimit`, Panic Firewall & `Wasm-Det` sandbox | `gift-mk-src-za` + `gift-mk-memir` + `ABI-S1`/`ABI-S2` budget gating |
| **`D06`** | High-Performance Computing, Numerical Simulation & GPU/SIMD Compute | `CORE-MATH` deterministic floats, fixed binary-tree parallel reductions, `Disjoint Fork-Join`, `profile-compute` (VLA-SIMD/SPIR-V) | Octagon disjointness proofs + `gift-mk-gpu-spirv` + `gift-tcb-core` |
| **`D07`** | Compilers, Static Analysis, Formal Verification & Developer Toolchains | Immutable SSA/CST, `GFI2-GUA` incremental boundaries, deterministic `Op-Count`/`rlimit`, `gift.causal_quadruple.v1` | `gift-tcb-core` (LRAT + `EQ_CHAIN` + `ADT_RULE`) + 6-way DDC |
| **`D08`** | AI/ML Orchestration, Agent Governance & Deterministic Evaluation | `std.ai` `Untrusted<AgentProposal>` isolation, `GATE-Z3` zero-sovereignty proposals, `ZoneA` policy gating, `GFTREC01` replay | `GATE-Z1`–`GATE-Z5` + `gift-verdict-mux` evidence infimum (no laundering) |
| **`D09`** | Supply Chain, Logistics, E-Commerce, ERP & Long-Running Workflows | `PersistedCPS` long-running Sagas, `#N` wire evolution & `EpochLens`, `std.outbox` fencing & bitemporal audit | `gift-mk-epoch-lens` + `FARKAS_I256` inventory/quota conservation |
| **`D10`** | Healthcare, Regulated Compliance Auditing & Critical Public Infrastructure | Immutable bitemporal audit logs, `Secret<T>` privacy isolation, deterministic `GFTREC01` forensic replay, Fail-Closed safety interlocks | `gift-tcb-core` + `gift-mk-src-za` + `gift-mk-crypto-ct` |

## 12. `v0.2.0` Workspace Implementation Anchor Map

The table below preserves the mapping between core compiler algorithms/specifications and their in-repo implementations. See [Cargo.toml](../Cargo.toml), [ARCHITECTURE.md](../ARCHITECTURE.md), and [PROJECT_STATUS.md](../PROJECT_STATUS.md) for current workspace topology and implementation evidence.

| Owning Crate / Spec Layer | In-Repo Implementation Paths | Constitutional Responsibility & Verifiable Contract |
| :--- | :--- | :--- |
| **`gift-ir`** | `crates/gift-ir/src/{egraph,sccp_gvn_licm,sea_of_nodes_gcm,liveness_layout,polyhedral_vec,ipo_inliner,structurizer,repr_synth}.rs` | Fuel-bounded E-Graph, SCCP/GVN/LICM, Cliff Click GCM, sparse liveness + Pettis-Hansen + 64B cache-line packing, GCD/Banerjee + SLP, Tarjan SCC + 32 KiB L1i IPO, CFG-to-AST structurizer, automatic bit-width and stable wire-tag synthesis |
| **`gift-codegen`** | `crates/gift-codegen/src/{regalloc,ssa_graph_color,simd_native,persisted_cps_emit,x86_64,elf64,pe64,aarch64,macho64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece,rust_bindgen,polyglot_bindgen}.rs` | Linear-Scan and George-Appel IRC register allocation, native AVX2/NEON SIMD, `GFCPS1` + Axiom A2 persisted continuations, 0-`rustc` x86-64 (ELF64/PE32+) / AArch64 (ELF64/Mach-O64) / RV64 (ELF64) / Wasm-Det / SPIR-V 1.6 emitters, optional 9-pass Three-Zone Rust-0 ejection, and Rust/TS/Python/WIT bindgen |
| **`gift-verify`** | `crates/gift-verify/src/range_cert.rs` | Wall 2 `VerifiedRange` exact `i128` interval certificate synthesis and verification (backing proof-driven overflow/bounds-check erasure) |
| **`gift-runtime`** | `crates/gift-runtime/src/diff_oracle.rs` | 3-way bit-exact differential equivalence oracle (unoptimized `UpqVm` / optimized `UpqVm` / external native lane) + deterministic `ddmin` shrinking |
| **Core Architecture Specs** | [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md`](../docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md) | Details the Selective Control pure-intent vs. representation separation law and six-target 0-`rustc` codegen quality standards (indexed in [`docs/architecture/README.md`](../docs/architecture/README.md)) |

> **Machine Index Anchors**: Full diagnostic registry in `machine/diagnostics_v1.json`, fused repo assets in `machine/repo_fused/`, and unified buildable Lean 4.36.0 proof project in `proofs/lean4/` and `machine/proof_registry_v1.json`.
