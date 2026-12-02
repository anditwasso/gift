> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)

# 02 · Type System, Effect Modules, Cross-Architecture Determinism & Negative Capability Lattice

| Metadata Field | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-02` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Normative Status** | `Normative` |
| **Normative Language** | The keywords `MUST`, `MUST NOT`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Scope and Normative Conventions

This specification defines the static semantic kernel of Gift Core v1.0: $\mathbf{JPI}_5$ five-dimensional joint principal inference and the complete variance table, the 7 orthogonal module dependency subgraphs with `GFI2-GUA` nominal cycle-breaking, the four-level total-order visibility lattice, RFC 2451 coherence and zero user specialization, 100% cross-architecture deterministic arithmetic/float/ZST layout, the 5-axis suspension/freeze-safety negative capability lattice and 6 execution-boundary gates, plus effect-handler resumption multiplicity, `Outcome4`/`UnwindTier` boundaries, the 6×6 recovery combinator algebra, CALM three-tier monotonicity, and `PersistedCPS` epoch classification contracts.

## 2. $\mathbf{JPI}_5$ Five-Dimensional Joint Principal Inference and Complete Variance Table

### 2.1 $\mathbf{JPI}_5$ Five-Dimensional Joint Principal Inference (Rank-1, Zero Proof Tax)

Within a single constraint-solving fixed point, the compiler jointly infers five dimensions of static metadata for every expression, strictly enforcing **Rank-1 polymorphism** and **Zero Proof Tax**:

$$\Gamma \vdash e : (\tau,\; q,\; \varepsilon,\; \phi,\; \kappa)$$

| Dimension | Symbol | Mathematical Domain / Solver | Inference Role & Convergence Constraint |
| :--- | :--- | :--- | :--- |
| **1. Value & Polymorphic Type** | $\tau$ | Rank-1 Hindley-Milner + nominal unification | Derives concrete types and generic arguments `.<T>`; Rank-1 generalization is allowed only on top-level functions and local `bind`s; user source `MUST NOT` declare arbitrary Rank-N types |
| **2. Resource Multiplicity** | $q$ | Three-element multiplicity semiring $\mathcal{Q} = \{0, 1, \omega\}$ | Automatically derives usage multiplicity per binding: `0` (compile-time erased), `1` (strictly linear $\Box_1$, e.g., `ZstLinear` and `BufLease`), $\omega$ (shareable/copyable value) |
| **3. Effect & Error Rows** | $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$ | Row-polymorphic set lattice | Jointly infers first-class `by PortA, PortB` effect rows and error propagation rows without `async`/`await` function coloring |
| **4. Index Refinements & Cardinality** | $\phi \in \mathcal{I}_{\text{Oct}}$ | Packed Octagon abstract domain ($W_{\max}=16$) + `QF_IDL` | Automatically propagates integer intervals and slice-length invariants ($0 \le i < \text{len}(a)$), eliding redundant overflow/bounds checks without requiring user proof terms |
| **5. Negative Capabilities & Zones** | $\kappa(\tau), \mathcal{Z}$ | Five-axis Boolean lattice $\mathbb{B}^5$ + MVS-2A borrow regions | Automatically derives `Copy`/`Send`/`Codec`/`Persisted`/`PureFrozen` capability vectors and Zone A/B/C compliance tags by conjunction |

**Rank-1 & Restricted Rank-2 Allowlist**:
- For any unambiguous valid expression, $\mathbf{JPI}_5$ `MUST` converge to a unique most-general principal type; ambiguity emits `E-TYP-AMBIGUOUS`.
- The sole built-in Rank-2 signature entry point permitted by this specification is `Secret<T>::expose_scoped` (see Section 5.2 Gate 3); user code `MUST NOT` declare higher-rank universal quantifiers.

### 2.2 Variance Lattice and Complete Variance Table

Define the four-element variance lattice $\mathcal{V} = \{\mathbf{*}, \mathbf{+}, \mathbf{-}, \mathbf{=}\}$ (bivariant, covariant, contravariant, invariant), satisfying $\mathbf{*} \sqsubseteq \mathbf{+} \sqsubseteq \mathbf{=}$, $\mathbf{*} \sqsubseteq \mathbf{-} \sqsubseteq \mathbf{=}$, and $\mathbf{+} \sqcup \mathbf{-} = \mathbf{=}$.

| Type Constructor | Type Param(s) | Normative Variance | Static Soundness Basis & Mandatory Constraints |
| :--- | :---: | :---: | :--- |
| **Pure-value `View<T>` / `FrozenView<T>`** | `T` | **Covariant (`+`)** | Read-only immutable value view forbidding writes; sound iff `T` contains no interior mutability |
| **Pure immutable containers** (`Array<T, N>`, `[T]`, `T?`, tuples, pure `type`) | `T` | **Field-joined (`+` for pure read)** | Automatically tightens via lattice join $\sqcup$ if any field has interior mutability or contravariant positions |
| **Interior-mutability containers** (`Cell<T>`, `Atomic<T>`, `Mutex<T>`, etc.) | `T` | **Strictly invariant (`=`)** | Supports both read and write; any composite type containing an interior-mutable field `MUST` downgrade that parameter to strictly invariant |
| **`BufLease<S, N>`** | `S`, `N` | **Both strictly invariant (`S: =`, `N: =`)** | `S` invariance prevents state-machine phase confusion; `N` invariance prevents capacity widening/narrowing causing DMA out-of-bounds |
| **`port P<T>`** | `T` | **Bidirectionally invariant (`=`)** | Dynamically dispatched ports expose both consumer and producer contracts and enforce strict invariance on all type parameters |
| **Function type `(A) -> R by Eff`** | `A` / `R, Eff` | **`A: -`; `R, Eff: +`** | Contravariant in parameters; covariant in return type and effect row |
| **`Secret<T>`** | `T` | **Covariant (`+`)** | Read-only access permitted solely inside `.expose_scoped`; confidentiality is enforced independently by the negative capability lattice and `pc_secret` |
| **`Phantom<T>`** | `T` | **Invariant by default (`=`)** | Explicitly blocks unintended covariance |

#### 2.2.1 Static Object-Safety Rules for `port P<T>`

Whenever `port P<T>` is used for dynamic dispatch, the compiler `MUST` verify (violations emit `E-PORT-NOT-OBJ-SAFE`):
1. Returning bare `Self` by value or taking bare `Self` by value in a non-receiver position is forbidden;
2. Dynamically dispatched methods `MUST NOT` carry independent method-level generic parameters `<U>`;
3. The receiver `MUST` be a controlled view or handle, and `MUST NOT` require `Self: Copy`;
4. The effect row `by Eff` `MUST` be statically closed at the port signature;
5. All type parameters remain bidirectionally invariant (`=`).

### 2.3 Effect Handler Resumption Multiplicity, Reentrancy, and Lexical Composition Laws

The static legality of an effect handler (`EffHandle`) is partitioned orthogonally along **Resumption Multiplicity (`ResumptionKind`)** and **Reentrancy (`Reentrancy`)**:

| Resumption Kind (`ResumptionKind`) | Continuation Invocations | CPS Frame Required | Linear Resource ($\Box_1$) & Context Constraints |
| :--- | :---: | :---: | :--- |
| **`AbortOnly`** | `0` (direct abort) | No (sync) | If linear resources are live across the effect site, requires `UnwindTier != Strict` (else `E-MEM-LINEAR-EARLY-EXIT`) |
| **`TailResumptive`** | `1` (tail resume) | No (zero CPS frame) | Permitted in non-CPS synchronous contexts and Zone A pure port adapters |
| **`OneShot`** | $\le 1$ | Yes (single-shot CPS) | Requires a CPS-capable context and must not be inside `Secret<T>::expose_scoped` (else `E-SEC-EXPOSE-CPS`) |
| **`MultiShot`** | $\ge 2$ | Yes (multi-shot CPS) | Strictly forbidden from capturing or spanning any live linear resource $\Box_1$ (else `E-EFF-LINEAR-MULTISHOT`) |

1. **Non-Reentrancy Guard**: Handlers marked `NonReentrant` `MUST NOT` recursively re-trigger the same effect while their frame is active (violations emit `E-EFF-NON-REENTRANT`).
2. **Lexical Scope & Sequential Composition Law**: Handler scope is strictly bound to its lexical/region boundary (popped on exit; never leaks to sibling blocks). When outer handler $H_{\text{out}}$ wraps inner handler $H_{\text{in}}$, sequential composition $H_{\text{out}} \circ H_{\text{in}}$ `MUST` satisfy the asymmetric elimination laws:
   $$\mathrm{handled}(H_{\text{out}} \circ H_{\text{in}}) = \mathrm{handled}(H_{\text{in}}) \cup \mathrm{handled}(H_{\text{out}})$$
   $$\mathrm{introduced}(H_{\text{out}} \circ H_{\text{in}}) = \big(\mathrm{introduced}(H_{\text{in}}) \setminus \mathrm{handled}(H_{\text{out}})\big) \cup \mathrm{introduced}(H_{\text{out}})$$

## 3. Module Dependency Topology, Visibility Lattice, and Coherence Iron Laws

### 3.1 Seven Orthogonal Module Dependency Subgraphs and `GFI2-GUA` Nominal Cycle-Breaking

Gift Core v1.0 maps file paths directly to modules (zero `mod` keyword) and partitions all cross-unit compiler dependencies into **7 orthogonal directed subgraphs**:

| # | Subgraph | Node & Edge Semantics | Cycle Constraint | Violation Diagnostic / Cycle-Breaking |
| :---: | :--- | :--- | :--- | :--- |
| 1 | **`G_pkg`** | Package-level dependency graph | **Strictly acyclic (DAG)** | Cross-package dependency cycles are rejected immediately (`E-MOD-PKG-CYCLE`) |
| 2 | **`G_mod`** | Intra-package file/module import graph | **Cycles allowed** | Modules within the same package may mutually reference type and function signatures via unified global symbol collection |
| 3 | **`G_layout`** | Composite type physical memory layout graph | **Must be acyclic (DAG)** | Recursive types `MUST` break cycles through indirection (heap handles, `View<T>`, slices, or arena indices); infinite value recursion emits `E-LAY-INF-SIZE` |
| 4 | **`G_const`** | Compile-time constant, array length & `TypeDesc` evaluation graph | **Strictly acyclic (DAG)** | Guarantees 100% termination of compile-time constant folding (`E-CONST-CYCLE`) |
| 5 | **`G_coh`** | `by` protocol instance coherence graph | **Strictly acyclic (DAG)** | Forbids cyclic evidence-instance derivation (`E-COH-CYCLE`) |
| 6 | **`G_eff`** | Function call, effect handling & termination-rank graph | **Recursion allowed in Zone B/C; well-founded in Zone A** | Zone A recursive edges `MUST` carry a static well-founded termination rank (else `E-EFF-NONTERM`) |
| 7 | **`G_abi`** | Cross-module nominal interface fingerprint graph (`GFI2-GUA`) | **Nominal cycle-breaking (DAG projection)** | Slot-level depth-1 nominal cycle-breaking preserving **0/1-hop Early Cutoff** |

- **No Wildcard Imports `*`**: `TopBindDecl` permanently forbids `*` wildcard imports at the grammar level (`E-SYN-WILDCARD-IMPORT`).

### 3.2 Four-Level Total-Order Visibility Lattice

Every top-level declaration belongs to a unique four-level total-order visibility lattice controlled via module boundaries and facade export rules (without adding `pub`/`export` lexical keywords):

$$\text{private(\_)} \;\sqsubset\; \text{pkg} \;\sqsubset\; \text{workspace} \;\sqsubset\; \text{public}$$

- **Zero-Keyword Structural Visibility Mapping** (no `pub`/`export` reserved words):
  1. `private(_)`: top-level declarations prefixed with a single underscore `_` inside a file (including `_foo` and `_Foo` types/ports/units) and private struct fields `_field` (cross-file access or literal construction emits `E-VIS-PRIVATE-FIELD`);
  2. `pkg`: non-`_`-prefixed top-level declarations in regular `.gift` files, visible across the current package by default;
  3. `workspace`: workspace-internal APIs re-exported by the pure declarative facade `workspace.gift` (path-level `TopBindDecl` only);
  4. `public`: public API symbols re-exported by the pure declarative facade `lib.gift` (path-level `TopBindDecl` only).
- **Single-Source Facade (SSOT) & Five Visibility Iron Laws**: `lib.gift` / `workspace.gift` are the sole normative source of exports (eliminating dual-source TOML export lists; the compiler derives a read-only `ExportManifest` digest unidirectionally at build time). (a) Every type and protocol referenced in an exported item's signature with visibility $v'$ `MUST` satisfy $v \sqsubseteq v'$ (`E-VIS-LEAK`); (b) private fields cannot be read or written across modules (`E-VIS-PRIVATE-FIELD`); (c) unexported private top-level items cannot be accessed across modules (`E-VIS-PRIVATE-ITEM`); (d) non-path statements (such as value bindings or destructuring) or re-exporting `private(_)` items in a facade emit `E-VIS-FACADE-NON-EXPORT`, and duplicate export names in the same facade emit `E-VIS-EXPORT-COLLISION`; (e) drift between a derived `ExportManifest` and the facade AST digest emits `E-VIS-MANIFEST-DRIFT`.

### 3.3 RFC 2451 Ordered Covered-Type Coherence and Zero User Specialization

1. **RFC 2451 Ordered Covered-Type Orphan Rule**: For an ordered type sequence $[T_0, P_1, \dots, P_n]$, a protocol instance is legal iff the protocol belongs to the current package, or there exists a local type $T_k$ such that no preceding position $[T_0, \dots, T_{k-1}]$ contains an uncovered bare type parameter (violations emit `E-COH-ORPHAN`).
2. **Global Uniqueness & Zero User Specialization**: Across the entire link closure, at most one `by` instance may exist for any protocol and unifiable type tuple (overlaps emit `E-COH-OVERLAP`); user specialization (`default`/`specialize`) is permanently forbidden.

### 3.4 Tier 0 Pure-Value `by` Protocols (5 Only) and `TypeDesc` Const-Folded Reflection

1. **Only 5 Tier 0 Pure-Value `by` Protocols**: `Eq`, `Ord`, `Hash` (cross-architecture `DetHash`), `Debug`, and `Codec` (providing both `GFCBOR1` and canonical JSON codecs). Tier 1 stdlib additionally provides built-in `by Arbitrary` strictly inside the `TestOnly` compilation domain (never enters production binaries).
2. **Unique Non-Overridable `by Debug` for `Secret<T>`**: The compiler supplies the sole non-overridable `by Debug` instance for `Secret<T>`, always formatting as `"Secret(<redacted>)"`. User code `MUST NOT` define custom `by Debug`/`Eq`/`Hash`/`Codec` for `Secret<T>` (`E-SEC-FORBIDDEN-IMPL`).
3. **`TypeDesc` Const-Folded Reflection**: `type_desc.<T>()` folds 100% at compile time along `G_const` into static read-only structural metadata (nominal path, field names, fixed bit widths, wire tags `#N`, and `redacted` flags), with zero runtime RTTI, and `MUST NOT` bypass visibility or `.expose_scoped`.

## 4. 100% Cross-Architecture Deterministic Arithmetic, Floats, and ZST Dichotomy

### 4.1 Complete Removal of User-Space `usize`/`isize` and Zone C `PtrInt`

1. User space permanently forbids `usize`/`isize`; all lengths, indices, offsets, and counters `MUST` use explicit fixed-width integers (`U8..U128`, `I8..I128`).
2. Only Zone C provides platform pointer-width integer **`PtrInt`**, permanently bound to four negative capabilities: **`!Codec`, `!DetHash`, `!Persisted`, `!ZoneA`** (violations emit `E-ZONE-PTRINT-FORBIDDEN`).

### 4.2 Deterministic Integer Arithmetic and Frozen `ArithFault` Codes (`0x0010..0x0015`)

Bare `/`, `%`, `-x`, out-of-bounds slicing, and `+`/`-`/`*`/`<<`/`>>` not statically proved overflow-free `MUST NOT` cause UB on any architecture; they deterministically trap with **`ArithFault`** (mapped uniformly at `GFABI1` boundaries to **`Outcome4 { tag: 3 (HALT), code_or_meta: 0x0010..0x0015 }`**; for recoverable errors, invoke `.checked_*` returning `T?` and propagate via `?` into `Outcome4::FAIL`):

| Frozen Code | Symbol Name | Trigger Condition |
| :---: | :--- | :--- |
| **`0x0010`** | `ArithFault::Overflow` | Bare `+`, `-`, `*` exceeds the target fixed bit-width range |
| **`0x0011`** | `ArithFault::DivByZero` | Right operand of bare `/` is `0` |
| **`0x0012`** | `ArithFault::RemByZero` | Right operand of bare `%` is `0` |
| **`0x0013`** | `ArithFault::SignedMinOverflow` | Signed minimum value triggers `-MIN`, `MIN / -1`, or `MIN % -1` |
| **`0x0014`** | `ArithFault::ShiftOutOfRange` | Right operand $k \ge W$ for bare `<<` or `>>` ($W$ = left operand bit width) |
| **`0x0015`** | `ArithFault::BoundsFault` | Slice/array index out of bounds (runtime trap when $0 \le i < \text{len}$ is not statically proved) |

### 4.3 Orthogonal `Outcome4` vs. `UnwindTier` Boundaries and `SuppressedCleanupRing<4>`

The dynamic exit semilattice (`Outcome4`) and static unwind tier (`UnwindTier`) are two strictly orthogonal semantic axes; no specification, code, or ABI mapping `MAY` conflate them (variants such as `Outcome4::TypedErr` / `BoundedAbort` / `HostPanic` or 1-indexed tags `1..4` are strictly forbidden):

1. **Dynamic Exit Semilattice `Outcome4<T, E>` (strictly 0-indexed total order)**:
   $$\text{Ok}(0) \;\sqsubset\; \text{Fail}(1) \;\sqsubset\; \text{Cancel}(2) \;\sqsubset\; \text{Halt}(3)$$
   - `Ok(0)`: normal completion yielding value `T`.
   - `Fail(1)`: recoverable domain or validation error `E` (propagated via `T?` / `?` at the surface).
   - `Cancel(2)`: structured-concurrency cancellation carrying a unified `CancelReason`; **exogenous cancellation** (`Manual`, `NurseryCancelled`, `DeadlineExceeded`, `FuelExhausted`, `Shutdown`) outranks `Fail`, whereas **endogenous sibling cancellation** (`SiblingFailed`, `SiblingHalted`) ranks below the primary `Fail` that triggered it in nursery aggregation (recorded into `SuppressedCleanupRing<4>`, never overwriting the primary `Fail`).
   - `Halt(3)`: unrecoverable deterministic trap carrying `HaltReason` (including `ArithFault 0x0010..0x0015`, `HardBudgetViolation`, and E2 non-idempotent timeout `AmbiguousHalt`); `Halt` strictly dominates `Cancel`/`Fail`/`Ok` in every aggregation.
2. **Static Unwind Tier `UnwindTier` (2-bit static metadata, orthogonal to `Outcome4`)**:

| 2-Bit Code | Tier Name | Runtime Semantics | Applicable Zone & Linear Resource Rules |
| :---: | :--- | :--- | :--- |
| **`00`** | `Strict` (`NoUnwind`) | Zero unwinding; forbids any exception or early exit | Zone A pure core and uninterruptible critical sections; unconsumed linear value on early exit emits `E-MEM-LINEAR-EARLY-EXIT` |
| **`01`** | `Iso` (`TypedErr`) | Permits typed `Fail` paths with LIFO destruction only | Zone B standard logic; requires side-effect-free deterministic destructors on linear resources |
| **`10`** | `Adj` (`BoundedAbort`) | Supports bounded `Fail`/`Cancel` cleanup and `BufLease` DMA orphan handoff | Zone B/C async and DMA boundaries (`BufLease` submission is permitted only at `Adj`; else `E-MEM-DMA-TIER-VIOLATION`) |
| **`11`** | `HostPanic` (Panic Firewall) | Zone C host `catch_unwind` firewall catches panics and folds them into `Outcome4::Halt` | Strictly Zone C external FFI / host adapter boundaries |

3. **MECE Budget-Exhaustion Partition**:
   - Cooperative `within` / Zone B soft fuel or deadline exhaustion `MUST` map to `Outcome4::Cancel(DeadlineExceeded | FuelExhausted)`;
   - Hard sandbox / Zone A invariant / stack ceiling or hard `within` budget violations `MUST` map to `Outcome4::Halt(HardBudgetViolation)`.
4. **Head-Pinned `SuppressedCleanupRing<4>` Law**: Secondary non-`Ok` outcomes arising during LIFO cleanup are recorded in a fixed 4-slot ring; the first 4 entries (indices `0..4`) are permanently **Head-Pinned** (never overwritten from the tail), subsequent entries saturatingly increment `overflow_count: U32`, and every write monotonically updates `highest_suppressed = merge(highest_suppressed, tag)`. Non-`Ok` unwind exits `MUST` reject `Ok` suppression writes and merge any higher-severity cleanup tag into the final outcome.

### 4.4 Shifts, Saturating Conversions, and Unified `CORE-MATH` Baseline

1. **Shift Rules**: Shift right operands are uniformly `U32`; bare shifts check $k < W$ (trapping `0x0014` on overflow); `.wrapping_shl(k)` / `.wrapping_shr(k)` lock the effective shift amount to `k & (W - 1)` across all architectures.
2. **Saturating Float Conversions**: `.to_i64_sat()` (and sibling signed/unsigned saturating conversions) lock **`NaN -> 0`**, positive overflow to `MAX`, negative overflow to `MIN` (`0` for unsigned), and finite truncation toward zero across all architectures.
3. **Unified `CORE-MATH` Baseline**: Basic `F32`/`F64` arithmetic follows [IEEE 754-2019](https://standards.ieee.org/standard/754-2019.html) RNE rounding and Canonical Quiet NaN; transcendental functions link `gift-libm` built on [CORE-MATH](https://gitlab.inria.fr/core-math/core-math) (MIT, $\le 0.5\text{ ULP}$ correctly rounded) across all targets.

### 4.5 Orthogonal ZST Dichotomy (`ZstImmortal` vs. `ZstLinear` Late Erasure)

Gift Core v1.0 forbids blindly erasing all zero-sized types (ZSTs) prior to static analysis and enforces the **Orthogonal ZST Dichotomy**:

| Category | Static Predicate | Erasure Timing & Linear/ABI Semantics |
| :--- | :--- | :--- |
| **`ZstImmortal`** | Pure-value ZST with unrestricted multiplicity ($q = \omega$) and no drop side effects (e.g., `Unit`, pure marker types) | Erased early in internal Gift ABI (0B); materialized as a 1B sentinel `0x00` (`size=1, align=1`) + no-op `VWT` across `GFABI1` FFI boundaries (including standalone params/returns and exported struct fields); encoded as 1B `0xF6` on the `GFCBOR1` wire to prevent amplification |
| **`ZstLinear`** | Capability token, proof witness, or lock credential ZST with strict linear multiplicity ($q = 1$, $\Box_1$) | **Late Erasure**: retains full SSA chains and consumption checks through NLL, Place Trie partial-move analysis, `UnwindTier` closure, and Wall 2 Gate 2, erasing only at internal backend entry; **bare `ZstLinear` (and transparent wrappers thereof) `MUST NOT` cross `GFABI1` boundaries** (`E-ABI-LINEAR-ZST-FORBIDDEN`, preventing byte-copy forgery of $\Box_1$ tokens) |

### 4.6 `Decimal<S>` and SI `unit` Dimensional/Nominal Algebra

- **`Decimal<S>` (4-Tier Fixed-Point Domain)**: Fixed-point integer with compile-time scale `S: U32` (e.g., `Decimal<2>`), supporting statically aligned addition/subtraction and multiplication/division with explicit rounding policies (`HalfEven` / `Floor` / `Trunc`), forbidding implicit precision truncation or implicit conversion with IEEE floats.
- **SI `unit` Dimensional Algebra**: `unit` declarations (`UnitDecl`) form a compile-time Abelian group over exponent vectors $(m, kg, s, A, K, mol, cd)$, supporting zero-cost same-dimension addition/subtraction, algebraic exponent simplification under multiplication/division, and explicit conversion-factor checks to prevent aerospace and financial unit-mixing bugs.

## 5. Five-Axis Suspension & Freeze-Safety Negative Capability Lattice and Six Execution-Boundary Gates

### 5.1 Five-Axis Negative Capability Lattice $\kappa(\tau)$ and Implication Law

For every type $\tau$, $\mathbf{JPI}_5$ automatically derives its 5-axis negative capability vector by conjunction (including `PureFrozen` to support pre-monomorphization and cross-`.so`/`.dll` VWT/PWT static checks):

$$\kappa(\tau) = (\text{Copy},\; \text{Send},\; \text{Codec},\; \text{Persisted},\; \text{PureFrozen}) \in \mathbb{B}^5$$

satisfying $\mathbf{PureFrozen}(\tau) \iff \mathbf{Send}(\tau) \land \neg\text{HasLinear}(\tau) \land \neg\text{HasArena}(\tau) \land \neg\text{HasInteriorMut}(\tau) \land \neg\text{HasFinalizer}(\tau)$, written as the generic bound `T by PureFrozen`.

**Persistence Implication Law**:

$$\mathbf{Persisted}(\tau) \implies \mathbf{Codec}(\tau) \land \mathbf{Send}(\tau)$$

Any type lacking `Codec` or `Send` (including `PtrInt`, `FrozenView<T>`, `Secret<T>`, `BufLease<S, N>`, local `Arena` handles, raw OS file descriptors, and any `InteriorMut` local handle) is automatically inferred as **`!Persisted`**. Furthermore, **`!PureFrozen(Secret<T>)`** holds universally; supplying `Secret<T>` to a `T by PureFrozen` bound is forbidden (`E-SEC-FORBIDDEN-IMPL`).

### 5.2 Six Mandatory Static Execution-Boundary Gates

Whenever control flow crosses a sensitive execution boundary, the compiler `MUST` enforce the following 6 static gates (failing closed at compile time on violation):

| Gate | Boundary Name | Mandatory Static Verification Condition | Diagnostic Code |
| :---: | :--- | :--- | :--- |
| **Gate 1** | **Persisted CPS Yield Frame Boundary** | Every local variable in $V_{\text{live}}$ live across a persisted continuation suspension point `MUST` satisfy `Persisted(tau)` (automatically implying `Codec ∧ Send`) | `E-CAP-NOT-PERSISTED` |
| **Gate 2** | **Cross-Thread / `Fork-Join` Task Dispatch Boundary** | Closure captures transferred to child threads or cross-core tasks `MUST` satisfy `Send`; shared read-only values `MUST` satisfy `PureFrozen(T)` or be borrowed by the parent via `FrozenView<T>` (requiring `Send(T) ∧ !HasInteriorMut(T)`) | `E-CAP-NOT-SEND` / `E-MEM-PUREFROZEN-VIOLATION` / `E-MEM-FROZENVIEW-INTERIORMUT` |
| **Gate 3** | **`Secret<T>::expose_scoped` Rank-2 `!CPS` & CT Routing Boundary** | `.expose_scoped(\|plain\| ...)` uses built-in Rank-2 lifetime isolation: plaintext view `plain` cannot escape the closure, and the closure body `MUST` satisfy **`!CPS`** (covering direct `EffPerform` and transitive CPS effects via `Call`/`TailCall`). Any function containing `.expose_scoped` or holding `Secret<T>` is CT-tainted, routed strictly to the `Direct CT` lane, and never inlined into non-CT callers | `E-SEC-EXPOSE-CPS` |
| **Gate 4** | **`pc_secret` Persistence & External-Observation Ban** | While control flow executes under a `Secret<T>`-tainted branch context (`pc_secret = true`), the scope `MUST NOT` perform persisted snapshots (`GSP2`), flight-recorder writes (`GFTREC01`), network/log egress, or `CowFallback` dynamic allocations | `E-SEC-PC-PERSIST` |
| **Gate 5** | **Wire Codec & Deterministic Hash Boundary (`Codec` / `DetHash`)** | Values passed to `GFCBOR1`/JSON codecs `MUST` satisfy `Codec`; values passed to deterministic hashing `MUST` satisfy `DetHash` (hard-blocking `PtrInt` and `Secret<T>`) | `E-CAP-NO-CODEC` |
| **Gate 6** | **Zone Boundary & `TestOnly` Isolation Gate** | Zone A entry `MUST` reject all `!ZoneA` types/ports (including `PtrInt`, `port Atomic`, and `TestOnly` test ports); Zone C return values `MUST` be wrapped in `Untrusted<T>` | `E-ZONE-BOUNDARY` |

## 6. Recovery Algebra (`R1..R8`), Idempotency Lattice, CALM Three-Tier Monotonicity, and `PersistedCPS` Epoch Classification

### 6.1 Total-Order Idempotency Lattice and E2 Outbox Surjection

Static recovery legality rests on the core idempotency algebra, explicitly placing `Reconcilable` between `NonIdempotent` and `Compensatable` to form a lossless correspondence with the external E2 Outbox tripartition:

$$\text{NonIdempotent}(0) < \text{Reconcilable}(1) < \text{Compensatable}(2) < \text{KeyedIdempotent}(3) < \text{NaturallyIdempotent}(4) < \text{Pure}(5)$$

- `OpaqueNonIdempotentE2` $\leftrightarrow$ `NonIdempotent` (in-flight timeout `MUST` transition to `Halt(AmbiguousHalt)`; automatic retry forbidden);
- `ReconcilableE2` $\leftrightarrow$ `Reconcilable | Compensatable` (timeout enters query reconciliation or LIFO Saga compensation);
- `IdempotentE2` $\leftrightarrow$ `KeyedIdempotent | NaturallyIdempotent | Pure` (bounded backoff retry permitted).

### 6.2 Closed 6×6 Recovery Combinator Nesting Matrix and Static Laws `R1..R8`

The standard recovery algebra is closed over **6 primitive combinators**: `Retry`, `Timeout`, `Compensate`, `Fallback`, `CircuitBreaker`, and `Bulkhead` (hedged requests `Hedge` are a derived pattern of structured concurrency `RaceFirstOk` + `NaturallyIdempotent`, not a 7th combinator).

Static checking enforces 8 orthogonal laws:
- **`R1` (Retry Idempotency)**: `Retry` may wrap only operations satisfying `>= KeyedIdempotent`.
- **`R2` (Compensator Idempotency)**: The compensating action of `Compensate` `MUST` itself satisfy `>= KeyedIdempotent` with no nested compensation.
- **`R3` (`Cancel`/`Halt` Transparency)**: All 6 combinators (including `Fallback`, `CircuitBreaker`, and `Bulkhead`) `MUST NOT` swallow `Outcome4::Cancel` or `Outcome4::Halt`.
- **`R4` (Monotonic Deadline)**: `Timeout` `MUST` use only monotonic clocks (wall-clock time forbidden, `E-TIME-WALL-IN-DEADLINE`); nested `Timeout(Timeout)` is valid iff `inner <= outer`.
- **`R5` (Flat LIFO Saga)**: `Compensate` forbids nested `Compensate`; `Timeout(Compensate)` applies only to the forward leg and `MUST NOT` interrupt the compensating leg.
- **`R6` (Anti-Amplification & Anti-Blinding Nesting)**: Forbids illegal nestings that break retry boundaries, blind circuit breakers, or hold bulkhead permits during backoff.
- **`R7` (Bounded Recursion & Positive Bounds)**: Forbids `Retry(Retry)` retry storms; retry counts, backoff ceilings, breaker thresholds, and bulkhead capacities `MUST` be finite positive integers.
- **`R8a` / `R8b` (Epoch Purity & Parallel-Tx Ban)**: `R8a` forbids embedding deployment epochs or non-deterministic clock fields in idempotency keys (`E-UPG-IDEMPOTENCY-EPOCH`) and requires length-prefixed serialization against delimiter injection; `R8b` forbids sharing uncommitted distributed transactions across parallel `Fork-Join` branches.

The 6×6 matrix below defines the tri-state static verdict `[Outer][Inner]` (`Allowed` / `Conditional(Law)` / `Forbidden(Law)`):

| Outer \ Inner | `Retry` | `Timeout` | `Compensate` | `Fallback` | `CircuitBreaker` | `Bulkhead` |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`Retry`** | **Forbidden** (`R7` retry storm) | Allowed | **Forbidden** (`R6` use `Compensate(Retry)`) | **Forbidden** (`R6` masks `Fail`) | Allowed | Allowed |
| **`Timeout`** | Allowed | **Conditional** (`R4`: `inner <= outer`) | **Conditional** (`R5`: forward leg only) | Allowed | Allowed | Allowed |
| **`Compensate`** | Allowed | Allowed | **Forbidden** (`R5` flat LIFO Saga) | **Forbidden** (`R6` masks forward `Fail`) | Allowed | Allowed |
| **`Fallback`** | Allowed | Allowed | Allowed | Allowed (associative) | Allowed | Allowed |
| **`CircuitBreaker`** | **Forbidden** (`R6` hides per-attempt fail) | Allowed | Allowed | **Forbidden** (`R6` blinds breaker) | **Forbidden** (`R6` split-brain breakers) | Allowed |
| **`Bulkhead`** | **Forbidden** (`R6` holds permit in backoff) | Allowed | Allowed | Allowed | Allowed | **Forbidden** (`R6` permit deadlock) |

### 6.3 CALM Three-Tier Monotonicity (Unified 1-Indexed Tiers)

Distributed operations are partitioned along CALM (Consistency As Logical Monotonicity) into **3 unified 1-indexed tiers**:

| CALM Tier | Mathematical Property | Coordination Cost | Static Synthesis Rule |
| :--- | :--- | :---: | :--- |
| **`Tier 1` (`ZeroRttMonotone`)** | Monotone semilattice operations satisfying Associativity, Commutativity, and Idempotence (ACI) | `0 RTT` | Coordination-free concurrent execution; explicitly tagged in type/effect metadata (unsafe substring matching forbidden) |
| **`Tier 2` (`ZeroRttEscrow`)** | Bounded decrements backed by a local escrow quota (`quota_id`) | `0 RTT` (within quota) | Cumulative debits per `quota_id` satisfy $\sum \text{debit}(q) \le \min(\text{local\_budget}(q))$; escalates to `Tier 3` on exhaustion |
| **`Tier 3` (`CoordinationBarrier`)** | Non-monotone operations (CAS, unique deletes, global aggregate sealing) | $\ge 1\text{ RTT}$ | Inserts explicit consensus/quorum barriers on Zone A strong-consistency paths |

### 6.4 `PersistedCPS` Hot-Upgrade Epoch Classification (`Compat` / `Lens` / `Break`)

During cross-version hot upgrades, persisted continuations (`GSP2`) `MUST` be classified into one of three strictly disjoint and exhaustive categories:

| Epoch Class | Trigger Condition | Sole Legal Upgrade Strategy |
| :--- | :--- | :--- |
| **`Compat` (`ABI_COMPATIBLE`)** | Identical layout (`LayoutEquivalent`) or strictly additive new fields/states with deterministic defaults (`AdditiveDefault`) | `DirectNative` / `AdditiveDefaultLoad` |
| **`Lens` (`LENS_REQUIRED`)** | Deleted states, deleted fields, modified field types, new fields lacking defaults, or altered default values | `VerifiedEpochLens` (verified by Wall 2 `gift-mk-epoch-lens`) or `WasmDetBlueGreenDrain` |
| **`Break` (`BREAKING_REJECTED`)** | Reusing a tombstoned state/field tag `#k: _`, deleting an existing tombstone, schema conflicting with its own tombstone, state-machine rename, or epoch regression (`v2.epoch < v1.epoch`) | **`RejectBreaking` (Hard Reject)**: strictly forbidden via Lens or blue-green drain |
