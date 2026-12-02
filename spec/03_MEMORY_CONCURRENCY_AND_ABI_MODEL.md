> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md)

# Gift Core v1.0 — Memory, Concurrency, Zone Isolation, and ABI Model

| Field | Value |
| :--- | :--- |
| **Document ID** | `GIFT-SPEC-03-MEMORY-CONCURRENCY-ABI` |
| **Version** | `Gift Core v1.0` |
| **Status** | `Normative / Frozen (ABI)` |
| **Normative Language** | Key words `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `SHOULD NOT`, and `MAY` are interpreted per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) and [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174). |

## 1. MVS-2A Memory Model, Orthogonality Law, and Five-State Perceus LTS

Gift Core v1.0 enforces **MVS-2A (Mutable Value Semantics — 2-Alias)**:
1. Every composite value (excluding explicit $\Box_1$ linear resources and controlled handles) behaves semantically as an independent value.
2. Implicit shared mutability across aliases MUST NOT be exposed at the language level.
3. The compiler MUST lower logical value updates into $O(1)$ in-place writes and Perceus reuse whenever static uniqueness and freeze invariants hold.

Ownership, presence, data cardinality, and runtime aliasing are governed by the **Four-Axis Orthogonality Law** (mutually exclusive, collectively exhaustive):

| Orthogonal Axis | Domain | Checked At | Canonical Type / IR | Independence Invariant |
| :--- | :--- | :--- | :--- | :--- |
| **1. Value Presence** | `{Absent, Present}` / `{OK, FAIL, CANCEL, HALT}` | Type & exhaustiveness | `T?`, `Outcome4` | Independent of heap RC and container capacity |
| **2. Data Cardinality** | `0 <= len <= N` | Static `const N` + runtime capacity check | `BoundedVec<T,N>`, `BoundedMap<K,V,N>`, `BoundedSet<T,N>`, `BoundedStr<N>` | Independent of resource multiplicity $q$ |
| **3. Resource Multiplicity ($q$)** | Semiring $\mathcal{Q} = \{0, 1, \omega\}$ | Static (typeck + `PlaceTrie` + Wall 2 Gate 2) | `Erased` ($0$), `Linear` ($1$, $\Box_1$), `Unrestricted` ($\omega$) | $q = 1$ resources are statically unique and never shared via RC |
| **4. Physical Aliasing (`rc_word`)** | Five-state Perceus runtime LTS | Static uniqueness $\mathcal{U}$ + runtime `PerceusHeader` | Signed `rc_word: I64/I32` + `scoped_freeze_cnt: U16` | Applies exclusively to heap-backed $q = \omega$ values |

### 1.1 Object Header Layout

Every Perceus-managed heap object begins with a fixed header:
- **64-bit targets (16 B)**: `rc_word: I64 @0..8`, `scoped_freeze_cnt: U16 @8..10`, `hdr_flags: U16 @10..12`, `type_tag_or_vwt_idx: U32 @12..16`.
- **32-bit / `Wasm-Det` targets (8 B)**: `rc_word: I32 @0..4`, `scoped_freeze_cnt: U16 @4..6`, `hdr_flags: U16 @6..8`.

### 1.2 Five-State Monotonic Perceus LTS, 32-Bit Saturation, and `FrozenShared`

Let each live heap header state be $(r, f) \in \mathbb{Z} \times [0, 2^{16}-1]$, where $r = \mathtt{rc\_word}$ and $f = \mathtt{scoped\_freeze\_cnt}$. Define the atomic saturation limits **`RC_ATOMIC_SAT_LIMIT_32 = I32::MIN / 2 = -1_073_741_824`** (32-bit / `Wasm-Det`) and **`RC_ATOMIC_SAT_LIMIT_64 = I64::MIN / 2`** (64-bit), written generically as $R_{\text{sat}} = \lfloor I_{\min} / 2 \rfloor$. Every Perceus heap object resides in **exactly one** of five mutually exclusive, collectively exhaustive runtime states:

1. **`LocalUniqueUnfrozen`**: $r = 1 \land f = 0$ (sole state permitting in-place mutation and `reuse`).
2. **`LocalSharedOrFrozen`** (including **`FrozenShared`** whenever $f > 0$): $r \ge 1 \land (r > 1 \lor f > 0)$ (thread-local non-atomic RC; in-place write and `reuse` forbidden; `escape_atomic` and `freeze_perm` permitted iff $f = 0$).
3. **`EscapedAtomic`**: $R_{\text{sat}} \le r \le -1 \land f = 0$ (cross-thread atomic RC with $\mathrm{ref\_count} = -r$; `freeze_enter`/`freeze_exit` are no-ops; never returns to $r > 0$; never transitions to `PureFrozen`).
4. **`PureFrozen`**: $r = 0 \land f = 0$ (absorbing immortal state requiring `PureFrozen(T)`; all dup/drop/freeze ops are zero-cost no-ops; all writes, `reuse`, and frees trap).
5. **`Freed` ($\bot_{\text{freed}}$)**: terminal reclaimed state (any subsequent operation traps with `Outcome4::HALT`).

All legal transitions and explicit trap rules are governed by the following labeled transition system:

$$\frac{0 < r < I_{\max}}{(r, f) \xrightarrow{\mathrm{inc\_local}} (r + 1, f)} \;\textsc{(RC-IncLocal)} \qquad \frac{r > 1}{(r, f) \xrightarrow{\mathrm{dec\_local}} (r - 1, f)} \;\textsc{(RC-DecLocal)}$$

$$\frac{r = 1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{reuse}} (1, 0)} \;\textsc{(RC-Reuse)} \qquad \frac{r = 1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{free\_local}} \bot_{\text{freed}}} \;\textsc{(RC-FreeLocal)}$$

$$\frac{r > 0 \qquad f < 2^{16} - 1 \qquad \neg\mathrm{HasInteriorMut}(T)}{(r, f) \xrightarrow{\mathrm{freeze\_enter}} (r, f + 1)} \;\textsc{(RC-FreezeEnter)} \qquad \frac{r > 0 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{freeze\_exit}} (r, f - 1)} \;\textsc{(RC-FreezeExit)}$$

$$\frac{r > 0 \qquad f = 0 \qquad \mathrm{Send}(T)}{(r, f) \xrightarrow{\mathrm{escape\_atomic}} (-r, 0)} \;\textsc{(RC-Escape)} \qquad \frac{r > 0 \qquad f = 0 \qquad \mathrm{PureFrozen}(T)}{(r, f) \xrightarrow{\mathrm{freeze\_perm}} (0, 0)} \;\textsc{(RC-PermFreeze)}$$

$$\frac{r < 0 \qquad r > R_{\text{sat}} \qquad f = 0}{(r, f) \xrightarrow{\mathrm{inc\_atomic}\;(\mathrm{Relaxed})} (r - 1, 0)} \;\textsc{(RC-IncAtomic)} \qquad \frac{r < -1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{dec\_atomic}\;(\mathrm{Release})} (r + 1, 0)} \;\textsc{(RC-DecAtomic)}$$

$$\frac{r = -1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{dec\_atomic}\;(\mathrm{Release});\;\mathrm{fence}(\mathrm{Acquire})} \bot_{\text{freed}}} \;\textsc{(RC-FreeAtomic)} \qquad \frac{r = 0 \qquad f = 0}{(0, 0) \xrightarrow{\mathrm{dup/drop/freeze}} (0, 0)} \;\textsc{(RC-Immortal)}$$

$$\frac{r = 1 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{dec\_local/reuse/write}} \mathrm{HALT}} \;\textsc{(RC-DropWhileFrozen)} \qquad \frac{r > 0 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{escape\_atomic/freeze\_perm}} \mathrm{HALT}} \;\textsc{(RC-EscapeWhileFrozen)}$$

$$\frac{r = R_{\text{sat}} \qquad f = 0}{(r, f) \xrightarrow{\mathrm{inc\_atomic}} \mathrm{HALT}} \;\textsc{(RC-AtomicSatHalt)} \qquad \frac{r = I_{\max} \qquad (\neg\mathrm{PureFrozen}(T) \lor f > 0)}{(r, f) \xrightarrow{\mathrm{inc\_local}} \mathrm{HALT}} \;\textsc{(RC-LocalSatHalt)}$$

**Normative Prohibitions & Saturation Rules**:
1. **Strict Monotonicity**: Implementations MUST NOT transition from $r < 0$ to $r > 0$, MUST NOT transition from $r < 0$ directly to `PureFrozen` ($r = 0$) — atomic saturation MUST trap rather than immortalize — and MUST NOT perform in-place mutation or `reuse` unless $r = 1 \land f = 0$.
2. **Saturation & Underflow Traps**: Attempting `RC-FreezeEnter` at $f = 2^{16}-1$, `RC-FreezeExit` at $f = 0$ (for $r > 0$), `RC-IncAtomic` at $r = R_{\text{sat}}$, `RC-IncLocal` at $r = I_{\max}$ (when $\neg\mathrm{PureFrozen}(T) \lor f > 0$), or any operation on $\bot_{\text{freed}}$ MUST deterministically trap with `Outcome4::HALT`. Signed wraparound and permanent freeze saturation are strictly forbidden.
3. **Second-Class `FrozenView<T>`**: `FrozenView<T>` requires `!HasInteriorMut(T)` (`E-MEM-FROZENVIEW-INTERIORMUT`) and MUST NOT escape its lexical NLL borrow region into heap containers, static storage, persisted CPS frames, or return values (`E-MEM-VIEW-ESCAPE`). For $r \le 0$, freeze enter/exit are no-ops. Disjoint inline struct fields (proven by Place Trie) bypass whole-object `scoped_freeze_cnt` blocking.
4. **`PureFrozen(T)` Closure**: `PureFrozen(T)` holds iff $\mathrm{Send}(T) \land \neg\mathrm{HasLinear}(T) \land \neg\mathrm{HasArena}(T) \land \neg\mathrm{HasInteriorMut}(T) \land \neg\mathrm{HasFinalizer}(T)$ (`E-MEM-PUREFROZEN-VIOLATION`).

### 1.3 Uniqueness Lattice $\mathcal{U}$ and Deep-Uniqueness Zero-Promotion Law

Define the uniqueness lattice $\mathcal{U} = \{\bot, \mathbf{Unique}_1, \mathbf{Shared}_\omega\}$ with $\bot \sqsubseteq \mathbf{Unique}_1 \sqsubseteq \mathbf{Shared}_\omega$. For any projection path $p = x.f_1.\dots.f_k$:

$$\mathcal{U}_{\text{eff}}(p) \;=\; \bigsqcup_{i=0}^{k} \mathcal{U}(x.f_1.\dots.f_i)$$

When `never: CowClone` (equivalent to `within CowClone(0)`) is active — which is mandatory in $Z_A$ — and $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$, the compiler MUST NOT synthesize `CowClone` and MUST reject compilation with `E-MEM-PROMOTE-FORBIDDEN`.

### 1.4 Strict Linear ($\Box_1$) Unwind Tiers, Five-State `InitState` / `PlaceTrie`, and Brandner NLL

| Unwind Tier | `UpqNode.meta.UnwindTier` | Applicable Zones | Early-Exit & Cleanup Obligation |
| :--- | :---: | :--- | :--- |
| **`Tier L-Strict`** | `00 (NoUnwind)` | $Z_A$ default; `never: EarlyExit` blocks | Early exit (`?`/`break`/`continue`) with live unconsumed $\Box_1$ is rejected (`E-MEM-LINEAR-EARLY-EXIT`). |
| **`Tier L-Iso`** | `01 (TypedErr)` | $Z_A$ permitted / $Z_B$ sync | All live $\Box_1$ MUST provide total, synchronous, zero-blocking, zero-alloc, zero-I/O LIFO cleanup. |
| **`Tier L-Adj`** | `10 (BoundedAbort)` | $Z_B$ persisted / $Z_C$ async | Cleanup lowers to adjoint compensation frames pushed onto `CausalFrame` and drained in strict LIFO order. |
| **FFI Firewall** | `11 (HostPanic)` | $Z_C$ boundary only | Traps foreign panics/unwinds into `Outcome4::HALT`. |

**Complete Five-State `InitState` Representation (2-Bit Lattice + Orthogonal Structural Decomposition)**:
Each `PlaceTrie` node $p$ (including array projection `a[*]` and enum payload `e@Tag.f`) tracks two strictly orthogonal properties: a 2-bit initialization lattice $(I_{\text{may}}, U_{\text{may}}) \in \{0,1\}^2$ (bitwise-OR join; bit encoding `I_may = bit 0 (0b01)`, `U_may = bit 1 (0b10)`) and a boolean `partial_moved` flag (true iff children are non-empty and heterogeneous). Together these form five mutually exclusive, collectively exhaustive node states:
1. **`BOTTOM (0b00, partial_moved=false)`**: Unreachable CFG state (exact lattice identity $\bot \sqcup x = x$).
2. **`INIT (0b01, partial_moved=false)`**: Definitely initialized ($I_{\text{may}}=1, U_{\text{may}}=0$).
3. **`UNINIT (0b10, partial_moved=false)`**: Definitely uninitialized or moved-out ($I_{\text{may}}=0, U_{\text{may}}=1$); diagnostic provenance `UninitReason { NeverInitialized, MovedOut }` is tracked outside the lattice join so `UNINIT(NeverInitialized) ⊔ UNINIT(MovedOut) = UNINIT` (never spuriously widening to `PARTIAL_MOVED`).
4. **`MAYBE (0b11, partial_moved=false)`**: Control-flow split state ($I_{\text{may}}=1, U_{\text{may}}=1$). Under `Tier L-Strict` and $Z_A$ $\Box_1$ resources, joining to `MAYBE` MUST fail with `E-MEM-LINEAR-SPLIT-STATE`. Under `Tier L-Iso`/`L-Adj`, `MAYBE` allocates a 1-bit stack drop flag.
5. **`PARTIAL_MOVED (0b11, partial_moved=true)`**: Structurally decomposed aggregate with heterogeneous children; drops recursively decompose to surviving leaves.

| `a \ b` | `BOTTOM (00)` | `INIT (01)` | `UNINIT (10)` | `MAYBE (11)` |
| :--- | :---: | :---: | :---: | :---: |
| **`BOTTOM (00)`** | `BOTTOM` | `INIT` | `UNINIT` | `MAYBE` |
| **`INIT (01)`** | `INIT` | `INIT` | `MAYBE` | `MAYBE` |
| **`UNINIT (10)`** | `UNINIT` | `MAYBE` | `UNINIT` | `MAYBE` |
| **`MAYBE (11)`** | `MAYBE` | `MAYBE` | `MAYBE` | `MAYBE` |

**Coupled Brandner 64-Loan NLL Dataflow & Deterministic Spill Rule**:
- Global CFG NLL is the single source of truth for borrow conflict checking (block-local duplicate checkers are forbidden).
- Fast-path active loans use a 64-bit bitset `LoanSet::Fast(u64)` (`0..64` loans, $O(1)$ bitwise ops), spilling deterministically to an inline zero-allocation 128 B bitset `LoanSet::Spilled([u64; 16])` for `64..1024` loans, capped at **`MAX_LOANS_PER_FN = 1024`** (`E-MEM-LOAN-LIMIT`).
- `BorrowKind` partitions into three disjoint kinds `{Shared, Mut, FrozenView}`. Moving or overwriting a loan-holder local MUST kill its held loan in `LoanKill(s)`:

$$\mathrm{LoanLiveIn}(s) = \mathrm{LoanGen}(s) \cup (\mathrm{LoanLiveOut}(s) \setminus \mathrm{LoanKill}(s)), \qquad \mathrm{InitIn}(s, p) = \bigsqcup_{r \in \mathrm{pred}(s)} \mathrm{InitOut}(r, p)$$

- If active loan $\ell$ borrows $q$ and $p$ overlaps $q$, then $\mathrm{InitIn}(s, q) = \mathrm{INIT}$ MUST hold and $s$ MUST NOT transition $p$ to `UNINIT` (`E-MEM-MOVE-WHILE-BORROWED`). Disjointness failure reports `E-MEM-DISJOINT-FAIL`.
- Moving out of abstract array projection `ProjElem::Index` (`a[*]`) without immediate replacement is forbidden (preventing silent sibling leaks). Loop back-edges compute least fixed points (`E-MEM-PARTIAL-LOOP`, `E-MEM-LOOP-BORROW-CONFLICT`).
- **Critical-Edge Splitting**: Every CFG critical edge $u \to v$ ($\mathrm{out\_deg}(u) > 1 \land \mathrm{in\_deg}(v) > 1$) MUST be split into $u \to w \to v$ prior to inserting Perceus `Dec`/`Drop`.
- **Two-Tier Borrow Analysis Boundary**: Tier 1 Brandner NLL (`Fast(u64)` + `Spilled([u64; 16])`) is normative in v1.0. Any future Tier 2 path-sensitive refinement (Polonius-style subset flow) MAY act strictly as a more permissive fallback on false-positive conditional-return conflicts while preserving Tier 1 soundness and `MAX_LOANS_PER_FN = 1024`.

**Five-Class Drop Obligations, Static Leaf Drop Set & Shell Reclamation**:
At any cleanup point $s$ (including explicit `OpCode::Drop` / `OpCode::DropReuse` on a `PARTIAL_MOVED` place, which MUST drop surviving leaves and transition the place to `UNINIT`), each node produces exactly one of five disjoint drop obligations: `NoOp`, `Static`, `Conditional` (1-bit flag, or discriminant-checked `EnumDiscriminant` when joining distinct enum variants `e@Tag0` vs `e@Tag1`), `PartialDecomposed` (LIFO surviving children followed by `FreeShell` for Perceus heap shells), or `RejectFrozen` (`HALT` if `scoped_freeze_cnt > 0`).

$$R(s, p) = \begin{cases} \varnothing & \text{if } \mathrm{Init}(s, p) \in \{\mathrm{UNINIT}, \mathrm{BOTTOM}\} \land \neg\mathrm{PartialMoved}(s, p) \\ \{p\} & \text{if } \mathrm{Init}(s, p) = \mathrm{INIT} \land \neg\mathrm{PartialMoved}(s, p) \\ \mathrm{cond\_drop}(\mathrm{flag}(p), p) & \text{if } \mathrm{Init}(s, p) = \mathrm{MAYBE} \land \neg\mathrm{PartialMoved}(s, p) \\ \bigcup_{f \in \mathrm{fields}(p)} R(s, p.f) \;\Vert\; [\mathrm{FreeShell}(p)\text{ if heap shell}] & \text{if } \mathrm{PartialMoved}(s, p) \end{cases}$$

Live leaves in $R(s, p)$ MUST be dropped in reverse declaration (LIFO) order before invoking `perceus_free_shell(p)`. Secondary errors raised during LIFO cleanup MUST NOT overwrite primary error $E_{\text{primary}}$; they MUST be recorded in the head-pinned `SuppressedCleanupRing<4>` (first 4 entries pinned; subsequent overflows saturate `overflow_count: U32`).

### 1.5 Four-Domain MECE Allocation Taxonomy

Every memory allocation in Gift Core v1.0 belongs to **exactly one** of four disjoint domains:
1. **Domain 1 — Inline Stack (`BoundedVec<T,N>`, `BoundedMap<K,V,N>`, `BoundedSet<T,N>`, `BoundedStr<N>`, scalars/structs)**: Zero heap allocation; permitted in $Z_A$/$Z_B$/$Z_C$; bounded by the Zone A 16 KiB stack ceiling (§1.6). `Bounded*` out-of-bounds `insert` MUST fail closed with an error (never silently clamp), `try_extend` MUST be atomic on `CapacityError`, and `Bounded*` containing `HasLinear(T)` elements MUST prohibit implicit drop-on-clear.
2. **Domain 2 — Perceus Managed Heap**: Value-semantic refcounted heap (§1.2); allocation (`OpCode::Alloc` and `CowClone`) is permitted in $Z_B$/$Z_C$ only ($Z_A$ permits in-place mutation of statically `Unique` passed-in values only). $Z_B$ MAY lower provably non-escaping lexical allocations onto a flat multi-stack fast path when stack budgets hold.
3. **Domain 3 — Generational / Topology-Frozen Arena (`GenerationalArena` / `FrozenTopologyArena`)**: Non-secret handle-addressed arena for $Z_B$/$Z_C$ graph/ECS/parallel workloads (`Secret<T>` storage is strictly forbidden here). Free-list slots whose generation reaches `U32::MAX` MUST be permanently retired rather than blocking subsequent allocations.
4. **Domain 4 — Constant-Time Secret Pool (`SecretArena`)**: Sole legal heap container for `Secret<T>` across all zones (§2.2).

### 1.6 Zone A 16 KiB Static Stack Ceiling

Define $\mathrm{ZONE\_A\_STACK\_CEILING} = \min(16{,}384,\; \mathrm{target.thread\_stack\_bytes} / 4)$ (default `16 KiB` for embedded and $Z_A$) with conservative ABI prologue/saved-register overhead $\mathrm{FRAME\_OVERHEAD} = 64\text{ B}$:

$$\mathrm{FrameBytes}(f) = \mathrm{FRAME\_OVERHEAD} + \sum_{s \in \mathrm{StackSlots}(f)} \mathrm{align\_up}(\mathrm{size\_of}(T_s),\; \mathrm{align\_of}(T_s))$$

$$\mathrm{CumStack}(f) = \mathrm{FrameBytes}(f) + \max_{g \in \mathrm{Callees}(f)} \mathrm{CumStack}(g)$$

For every $Z_A$ function $f$:
1. $\mathrm{CumStack}(f) \le \mathrm{ZONE\_A\_STACK\_CEILING}$ MUST hold statically; violation MUST fail compilation with **`E-MEM-STACK-BOUND`**.
2. Any $Z_A$ call-graph cycle without proven tail-call elimination (`OpCode::TailCall`) MUST fail with **`E-MEM-STACK-BOUND`** (and **`E-EFF-NONTERM`**).
3. All four ZST classes (§4.1) MUST contribute exactly `0 B` internally (`size_of == 0`).

## 2. Strict Zone A / B / C Isolation Axioms and `SecretArena` Quiesce

Program execution domains form a strict subzoning order $Z_A <: Z_B <: Z_C$.

### 2.1 Formal Isolation Axioms

1. **Unidirectional Dependency Axiom**:
   $$\frac{\mathrm{Zone}(f) = z_1 \qquad \mathrm{Zone}(g) = z_2 \qquad f \text{ calls } g}{z_2 <: z_1} \;\textsc{(Z-CallOrder)}$$
   $Z_C$ and $Z_B$ MAY call $Z_A$; $Z_B$ MAY invoke $Z_C$ only through an explicit `port` contract. $Z_A$ MUST NOT depend on, call, or capture any $Z_B$ or $Z_C$ effect, `PtrInt`, `port Atomic`, or `TestOnly` port (`E-ZONE-BOUNDARY`, `E-ZONE-PTRINT-FORBIDDEN`).
2. **Untrusted Ingress Axiom**:
   $$\frac{\mathrm{Zone}(f) = Z_C \qquad \mathrm{Zone}(\text{caller}) \in \{Z_A, Z_B\}}{\mathrm{ReturnType}_{\text{visible}}(f) = \mathrm{Untrusted}\langle T \rangle} \;\textsc{(Z-TaintIngress)}$$
   Unwrapping `Untrusted<T>` requires explicit parsing and validation.
3. **Confidentiality & CT Routing Axiom**:
   Any function whose signature mentions `Secret<T>` or whose body invokes `.expose_scoped` MUST be routed exclusively to a constant-time native backend (`.text.gift_ct`), MUST NOT be inlined into non-CT callers, MUST NOT invoke indirect function pointers/ports (`E-CT-INDIRECT-CALL`), and MUST store heap-allocated secrets exclusively in `SecretArena` (§2.2).
4. **Deductive Completeness Closure (Eliminating Unclassified States $\mathbf{U}$)**:
   Every computational boundary across all 8 orthogonal system dimensions (24 sub-axes) is classified by a total function $\tau : \mathcal{B}_{24} \to \{\mathbf{I}, \mathbf{M}, \mathbf{B}\}$ (Internal closure $\mathbf{I}$, Explicit mitigation $\mathbf{M}$, Hard mathematical/physical boundary $\mathbf{B}$):
   - *Floating-point & Units*: Discrete/decimal & SI units $\mathbf{I}$; IEEE-754 error envelopes $\mathbf{M}$; real-number uncomputability $\mathbf{B}$.
   - *Side Channels*: Instruction-level PC/branch CT $\mathbf{I}$; microarchitectural transient & physical DPA $\mathbf{M}/\mathbf{B}$.
   - *AI & Probability*: `Untrusted<T>` & Belnap conflict gating $\mathbf{M}$; external model calibration & spec-to-intent alignment $\mathbf{B}$.
   - *Weak Memory & Real-Time*: Restricted RC11 `{Acquire, Release, AcqRel, SeqCst}` $\mathbf{I}$; hardware WCET $\mathbf{M}$.
   - *Hot Upgrade & Open-World FFI*: Dual-epoch `EpochLens` / `Wasm-Det` draining $\mathbf{I}$; Zone C open-world FFI aliasing/UB $\mathbf{M}/\mathbf{B}$.
   - *Adversarial DoS & Multi-Agent Game Theory (MEV)*: Single-contract conservation & bounded parsing/proof quotas $\mathbf{I}/\mathbf{M}$; unbounded cross-pool MEV reachability and multi-agent mechanism-design incentive compatibility are explicitly classified as **Hard Boundary $\mathbf{B}$**.

### 2.2 `SecretArena` Per-Slot Quiesce State Machine and Anti-DSE Zeroization

`SecretArena` eliminates ABA read-after-zeroize and shutdown TOCTOU races through generational handles **`SecretSlotId { index, generation: U64 }`**, per-slot `used_len` tracking (preventing trailing zero-pad leakage), per-slot `slot_readers`, and a global `ACTIVE_CT_LEASES` quiesce counter. Every slot occupies exactly one of four states:

| Slot State | `in_use` | `slot_readers` | Legal Transitions & Guards |
| :--- | :---: | :---: | :--- |
| **`Free(gen)`** | `false` | `0` | `alloc_secret` (MUST check `!shutting_down` **inside the arena lock** and `gen < U64::MAX`) $\to$ `Live(gen + 1, used_len)` |
| **`Live(gen, len)`** | `true` | `0` | `enter_ct_read(id)` (MUST verify `in_use && generation == id.generation`) $\to$ `Reading(gen, len, 1)`; `zeroize_slot(id)` $\to$ `Free(gen)`; `quiesce_and_zeroize_all` $\to$ `ShutdownZeroed` |
| **`Reading(gen, len, k > 0)`** | `true` | `k` | `enter_ct_read` $\to$ `Reading(gen, len, k + 1)`; guard drop $\to$ `Reading(k - 1)` or `Live`; `zeroize_slot` returns `ActiveCtReaders(k)` without starving unrelated slots |
| **`ShutdownZeroed`** | `false` | `0` | Absorbing terminal state: waits for global `ACTIVE_CT_LEASES == 0`, zeroizes all slots, and rejects all subsequent `alloc_secret` / `enter_ct_read` calls fail-closed |

**Anti-DSE Zeroization Contract**:
- **Native `.text.gift_ct` backend**: MUST zeroize full slot pages via volatile stores (`write_volatile`) + `OpaqueMemoryBarrier()`, backed by `mlock` / `MADV_DONTDUMP` / `PROT_NONE` guard pages, and complete quiesce-and-zeroize prior to `_exit(0)`.
- **Safe-Rust VM / managed runtime (`#![forbid(unsafe_code)]`)**: MUST zeroize the full slot buffer, pass the entire mutable slice to `black_box(&mut *slice)`, and issue `compiler_fence(Ordering::SeqCst)` to inhibit dead-store elimination; specifications MUST explicitly distinguish this safe-Rust barrier from native `.text.gift_ct` hardware-assisted zeroization.

## 3. CALM Monotone Regions and Linear-Lease Concurrency Semantics

### 3.1 CALM Monotone Region Classification (Tier 2 `profile-distributed-ops`)

Grounded in the **CALM Theorem** (Hellerstein et al., CACM 2020) and **Bounded Escrow CRDTs** (Balegas et al., EuroSys 2015), distributed effect slices are classified into three coordination tiers:

| Tier | Static Condition | Coordination Lower Bound | Failure Mode / Escalation |
| :--- | :--- | :---: | :--- |
| **Tier 1 (Monotone)** | Every transition in the effect slice is statically proven monotone (ACI semilattice join) | `0 RTT` (coordination-free) | Any non-monotone read/write escalates conservatively to Tier 3. |
| **Tier 2 (Escrow-Bounded)** | Non-monotone numeric decrement remains strictly within a locally pre-allocated escrow quota | `0 RTT` (within quota) | Dynamic escrow exhaustion triggers a synchronous `>= 1 RTT` refill barrier. |
| **Tier 3 (Non-Monotone)** | General non-monotone state update or global invariant check | `>= 1 RTT` (explicit barrier) | Subject to CAP/FLP partition limits (`within` budget timeout $\to \mathrm{CANCEL}$). |

### 3.2 Zero-`Pin` Linear Completion I/O (`BufLease<S, N>` Four-State DMA Lifecycle)

All completion-based asynchronous I/O (`io_uring` / `IOCP`) eliminates `Pin` and self-referential futures via the strictly linear ($\Box_1$) type `BufLease<S, N>` ($S \in \{\mathrm{Idle}, \mathrm{Submitted}, \mathrm{Completed}\}$, static capacity $N : U_{64}$). Every DMA buffer occupies **exactly one** of four mutually exclusive, collectively exhaustive lifecycle states:

| DMA Lifecycle State | Type / Runtime Representation | Exclusive Owner | Legal Transitions |
| :--- | :--- | :--- | :--- |
| **1. `Owned`** | `BufLease<Idle, N>` or `BufLease<Completed, N>` | User space ($q = 1$) | Safe read/write, reset to `Idle`, return to pool, or `submit` $\to$ `InFlight` |
| **2. `InFlight`** | `IoFlight<N>` (holding `BufLease<Submitted, N>`) | Kernel DMA (`Tier L-Adj` only) | Zero user-space pointers/slices; terminal CQE $\to$ `Owned` (`Completed`); cancel/timeout $\to$ `Orphaned` |
| **3. `Orphaned`** | `(op_token, meta)` in `OrphanDmaTable` ($\mathcal{O}$) | Kernel async-cancel custody | Freeing forbidden; registered in $O(1)$ with `IORING_OP_ASYNC_CANCEL`/`CancelIoEx` so cancelled task exits deterministically; terminal CQE $\to$ `Reclaimed` |
| **4. `Reclaimed`** | Removed from $\mathcal{O}$ and returned to Perceus pool (or kernel `do_exit()` drain) | Buffer pool / OS kernel | Terminal state; entered solely upon terminal CQE (with `IORING_CQE_F_MORE` clear) or `SIGTERM` + `_exit(0)` kernel DMA drain |

$$\frac{b :_1 \mathrm{BufLease}\langle \mathrm{Idle}, N \rangle \qquad \mathrm{UnwindTier} = \mathrm{L\text{-}Adj}}{\mathrm{submit}(b) \xrightarrow{\mathrm{io\_submit}(op)} \mathrm{IoFlight}\langle N \rangle\;\text{(}\mathrm{Owned} \to \mathrm{InFlight}\text{)}} \;\textsc{(IO-Submit)}$$

$$\frac{f :_1 \mathrm{IoFlight}\langle N \rangle \qquad \mathrm{CQE}_{\text{terminal}}(op)\;\text{(no } \mathtt{IORING\_CQE\_F\_MORE}\text{)}}{(f, \mathrm{CQE}) \xrightarrow{\mathrm{io\_complete}(op)} \mathrm{BufLease}\langle \mathrm{Completed}, N \rangle\;\text{(}\mathrm{InFlight} \to \mathrm{Owned}\text{)}} \;\textsc{(IO-Complete)}$$

$$\frac{f :_1 \mathrm{IoFlight}\langle N \rangle \qquad \mathrm{cancel}(f)}{\langle f, \mathcal{O} \rangle \xrightarrow{\mathrm{io\_async\_cancel}(op)} \langle \mathrm{CANCEL}, \mathcal{O} \cup \{(op, \mathrm{meta}(f))\} \rangle\;\text{(}\mathrm{InFlight} \to \mathrm{Orphaned}\text{)}} \;\textsc{(IO-OrphanCancel)}$$

$$\frac{(op, m) \in \mathcal{O} \qquad \mathrm{CQE}_{\text{terminal}}(op)}{\langle \mathcal{O}, \mathrm{CQE} \rangle \xrightarrow{\mathrm{reclaim}(m)} \mathcal{O} \setminus \{(op, m)\}\;\text{(}\mathrm{Orphaned} \to \mathrm{Reclaimed}\text{)}} \;\textsc{(IO-OrphanReclaim)}$$

**Normative Requirements**:
1. Holding an `InFlight` `IoFlight<N>` inside `Tier L-Strict` MUST be rejected (`E-MEM-DMA-TIER-VIOLATION`).
2. User space holds zero raw pointers or slices to the buffer while in `InFlight` or `Orphaned`.
3. On cancellation or timeout, the runtime MUST NOT free the buffer; it MUST register $(op, \mathrm{meta})$ in `OrphanDmaTable` ($\mathcal{O}$) in $O(1)$ time and transition to `Reclaimed` solely upon observing the terminal CQE.

### 3.3 `Disjoint Fork-Join`, Weak Memory Ordering, and `PCT-d` Scheduling

1. **Octagon Disjointness**: For $m$ parallel branches accessing slices $[l_i, r_i)$ of array $A$, the compiler MUST prove $0 \le l_i \le r_i \le \mathrm{len}(A)$ and $\forall i \neq j.\; (r_i \le l_j) \lor (r_j \le l_i)$ (`E-MEM-DISJOINT-FAIL`). Per-core accumulators MUST align to `CACHE_LINE_SIZE` (64B / 128B; cross-branch sharing emits `W-MEM-FALSE-SHARING`).
2. **Deterministic Merge & Linear Cleanup**: Parallel regions MUST NOT capture scalar $q=1$ resources by value (`E-MEM-PAR-LINEAR-CAPTURE`) and MUST insert cooperative safepoints (forbidding uninterruptible blocking FFI in $Z_C$, `E-MEM-FORK-UNINTERRUPTIBLE-FFI`). After all $m$ branches join, outcomes merge by $\mathrm{HALT}(3) > \mathrm{CANCEL}(2) > \mathrm{FAIL}(1) > \mathrm{OK}(0)$ with smallest branch index as $E_{\text{primary}}$, remaining errors appended to `SuppressedCleanupRing<4>`, and `OK` sibling linear payloads cleaned in reverse index order $m-1 \dots 0$ (returning an unrecoverable `Tier L-Strict` `ZstLinear` requires proving all sibling branches free of `FAIL`/`CANCEL`/`HALT`, else `E-MEM-FORK-LINEAR-UNRECOVERABLE`).
3. **Zone A Deterministic Reduction**: Parallel floating-point reductions in $Z_A$ MUST follow a fixed balanced binary tree topology indexed by input position, guaranteeing bit-exact results independent of core count $P$.
4. **Weak Memory Ordering Boundary (RC11 Subset)**:
   - $Z_A$ MUST NOT contain raw atomics or fences (`E-MEM-ATOMIC-ZONE`).
   - $Z_B$ permits atomics solely via `port Atomic` with memory orders restricted to $\{ \mathrm{Acquire}, \mathrm{Release}, \mathrm{AcqRel}, \mathrm{SeqCst} \}$ (adhering to the race-free release-acquire/SC subset of RC11; Lahav et al., PLDI 2017). `Consume` and raw `Relaxed` synchronization are permanently prohibited (`E-MEM-ORDERING-ILLEGAL`).
5. **`PCT-d` Deterministic Concurrency Testing**: Under `port Sim`, the scheduler uses **PCT-$d$** (Burckhardt et al., ASPLOS 2010; default depth $d = 3$), providing a theoretical bug-detection probability lower bound of $\ge 1 / (n \cdot k^{d-1})$ for $n$ threads, $k$ scheduling points, and bug depth $\le d$.

## 4. `GFABI1` Binary Layout and C-ABI Cross-Boundary Contract

All fixed-width multi-byte integer fields in `GFABI1` and seams `S1`–`S4` MUST use **Little-Endian** byte order.

### 4.1 Layout Stability, `ZERO-PAD-INVARIANT`, and Four-Way MECE ZST Partition

1. **Declaration-Order Layout**: `GFABI1`-exported structs MUST be laid out strictly in declaration order with natural C alignment. Field reordering and niche compression are strictly prohibited across `GFABI1`.
2. **`ZERO-PAD-INVARIANT`**: Every alignment padding byte and inactive union payload byte MUST be explicitly zeroed (`0x00`) prior to crossing `GFABI1` in either direction.
3. **Four-Way MECE ZST Partition**: Zero-sized types partition exhaustively by multiplicity $q$ and `HasFinalizer`:

| ZST Class | Multiplicity $q$ | `HasFinalizer` | Internal Stack Size | `GFABI1` Boundary Rule | Erasure Phase |
| :--- | :---: | :---: | :---: | :--- | :--- |
| **`ZstErased`** | $0$ | `false` | `0 B` | **Forbidden** (`E-ABI-LINEAR-ZST-FORBIDDEN`) | Early (post-Wall-2 Gate 2) |
| **`ZstImmortal`** | $\omega$ | `false` | `0 B` | 1 B `0x00` sentinel (`size=1, align=1`) + no-op `VWT_v1` | Early (internal backend) |
| **`ZstFinalized`** | $\omega$ / Affine | `true` | `0 B` | 1 B `0x00` sentinel (`size=1, align=1`) + real `drop_fn` in `VWT_v1` | Late (after LIFO drop lowering) |
| **`ZstLinear`** | $1$ ($\Box_1$) | any | `0 B` | **Forbidden** (`E-ABI-LINEAR-ZST-FORBIDDEN`, incl. transparent wrappers) | **Late Erasure** (after NLL + `PlaceTrie` + `Tier L-*` + Gate 2) |

4. **Panic Firewall & Wasm WIT**: Every `GFABI1` entry and exit point MUST wrap execution in a non-bypassable Panic Firewall that catches any foreign unwind/exception and returns `Outcome4::HALT`. `GFABI1` projects deterministically to Wasm Component Model WIT / Canonical ABI.

### 4.2 Frozen Binary Layouts (`Outcome4`, `VWT_v1`, `PWT_v1`)

#### `Outcome4` (24 B, `align = 8`)
All fallible `GFABI1` functions MUST write `Outcome4` via a caller-provided explicit `OutPtr`. Inbound `tag >= 4` or non-zero `pad0` MUST fail closed as `HALT(3)`.

| Offset | Size | Field | Type / Constraint |
| :---: | :---: | :--- | :--- |
| `0x00` | 1 B | `tag` | `u8`: `0=OK`, `1=FAIL`, `2=CANCEL`, `3=HALT` (`>=4` invalid $\to$ `HALT`) |
| `0x01` | 7 B | `pad0` | `[u8; 7]`: MUST be all `0x00` |
| `0x08` | 8 B | `code_or_meta` | `u64`: error / `ArithFault` code (`0x0010..0x0015`) or metadata |
| `0x10` | 8 B | `payload_or_ptr` | `u64`: inline scalar payload or pointer |

#### `VWT_v1` — Value Witness Table (64 B, `align = 8`)
Generics exported across `.so`/`.dll` boundaries MUST lower to explicit `(VWT_v1*, PWT_v1*)` dictionary parameters.

| Offset | Size | Field | Type / Constraint |
| :---: | :---: | :--- | :--- |
| `0x00` | 2 B | `abi_version` | `u16`: MUST be `1` |
| `0x02` | 2 B | `cap_flags` | `u16`: Bit0 `IS_SEND`, Bit1 `IS_PURE_FROZEN`, Bit2 `IS_TRIVIAL_COPY`, Bit3 `IS_ZST_IMMORTAL`, Bit4 `HAS_LINEAR` (**MUST be `0` across `GFABI1`**), Bit5 `HAS_ARENA`, Bit6 `HAS_INTERIOR_MUT`, Bit7 `HAS_FINALIZER`; Bits 8..15 MUST be `0` |
| `0x04` | 4 B | `align` | `u32`: power-of-two alignment |
| `0x08` | 8 B | `size` | `u64`: byte size |
| `0x10` | 8 B | `stride` | `u64`: array element stride |
| `0x18` | 8 B | `type_id` | `u64`: nominal type fingerprint |
| `0x20` | 8 B | `clone_fn` | `u64`: function pointer (null if `!Copy` / no-op for `ZstImmortal`) |
| `0x28` | 8 B | `drop_fn` | `u64`: function pointer |
| `0x30` | 8 B | `move_fn` | `u64`: function pointer |
| `0x38` | 8 B | `zero_pad_fn` | `u64`: function pointer enforcing `ZERO-PAD-INVARIANT` |

#### `PWT_v1` — Protocol Witness Table (48 B, `align = 8`)

| Offset | Size | Field | Type / Constraint |
| :---: | :---: | :--- | :--- |
| `0x00` | 2 B | `abi_version` | `u16`: MUST be `1` |
| `0x02` | 2 B | `flags` | `u16`: MUST be `0` |
| `0x04` | 4 B | `method_count` | `u32` |
| `0x08` | 4 B | `super_pwt_count` | `u32` |
| `0x0C` | 4 B | `reserved_zero` | `u32`: MUST be `0` |
| `0x10` | 8 B | `trait_id` | `u64` |
| `0x18` | 8 B | `vwt_ptr` | `u64` (`*const VWT_v1`) |
| `0x20` | 8 B | `methods_ptr` | `u64` (`*const fn()`) |
| `0x28` | 8 B | `super_pwts_ptr` | `u64` (`*const *const PWT_v1`) |

### 4.3 Frozen Core-Extension ABI Seams (`S1`–`S4`)

| Seam | Structure | Size / Align | Frozen Contract Summary |
| :---: | :--- | :---: | :--- |
| **`S1`** | **`GFPORT1`** | 96 B / `align=8` | `magic("GFP1")@0`, `version(1)@4`, `op_flags@6` (Bit0 `IDEMPOTENT_RETRY`, Bit1 `READ_ONLY`, Bit2 `DETERMINISTIC_REPLAY`; Bits 3..15 `=0`), `port_id@8`, `op_id@12`, `req_ptr@16`, `req_len@24`, `resp_cap@28`, `resp_ptr@32`, `resp_len@40`, `budget_count@44`, `budget_ptr@48`, `causal_seq@56`, `outcome(Outcome4)@64..88`, `reserved_zero@88..96=0`. Payloads are `GFCBOR1` behind Panic Firewall. |
| **`S2`** | **`BudgetEntryV1`** | 24 B / `align=8` | `resource_kind@0` (`1..8` core, `0x8000..0xFFFF` custom), `flags@2` (Bits 0..3; Bits 4..15 `=0`), `pad0@4=0`, `limit@8`, `consumed@16`. Core MUST verify `resource_kind`, `flags`, `limit` unchanged, `pad0 == 0`, and $\mathrm{consumed}_{\text{before}} \le \mathrm{consumed}_{\text{after}} \le \mathrm{limit}$ on return. |
| **`S3`** | **`GFC3 EXT_CALL`** | `0b110` frame | Dispatched via injected `&[ExtCheckerFn]` (fail-closed on empty table); steps billed against $16 \cdot (48 + \mathrm{payload\_len})$ quota; reports `invoked_ext_mask: u16` to verdict multiplexer. |
| **`S4`** | **`UpqViewV1`** | 208 B / `align=8` | Read-only zero-copy `#[repr(C)]` view (`magic("UPQV")@0`, `version(1)@4`, `flags(0)@6`, `struct_size(208)@8`, `reserved_zero@12=0`, `spine_epoch@16`, `fn_def_id@24`, 10 × 16B `UpqSliceRef` at `32..192`, `reserved_ext@192..208=0`). |

## 5. Failure Modes, Threat Model, and Non-Goals

1. **Open-World Zone C Memory Corruption**: `GFABI1` enforces layout stability, zero-padding, panic containment, and `Untrusted<T>` tainting, but an unsandboxed C/C++ library in $Z_C$ can still corrupt arbitrary process memory. Production deployments MUST isolate untrusted $Z_C$ libraries via `RLBox`/`Wasm-Det` (or hardware `MPK+Seccomp`/`CHERI` under `profile-hw-isolation`).
2. **Hostile Kernel / DMA Hardware Faults**: `BufLease<S, N>` and `OrphanDmaTable` prevent user-space DMA use-after-free assuming a conforming OS kernel (`io_uring`/`IOCP`). Malicious or buggy DMA hardware without IOMMU isolation lies outside the language threat model (Hard Boundary $\mathbf{B}$).
3. **Weak Memory Completeness**: Restricting $Z_B$ to `{Acquire, Release, AcqRel, SeqCst}` avoids thin-air values (out-of-thin-air problem in C++11/RC11) at the cost of disallowing lock-free relaxed-only micro-optimizations outside $Z_C$.
4. **Network Partitions & Exact-Once Delivery**: CALM classification and `IdempotencyKey` (which MUST NOT depend on `code_epoch`) mitigate retries, but cannot overcome the Two Generals impossibility over lossy networks (Hard Boundary $\mathbf{B}$).

## 6. Normative References

- **Balegas, V., et al.** (2015). *Putting Consistency Back into Eventual Consistency* (Escrow CRDTs). EuroSys 2015.
- **Burckhardt, S., Kothari, P., Musuvathi, M., & Nagarakatte, S.** (2010). *A Randomized Scheduler with Probabilistic Guarantees of Finding Bugs* (PCT-$d$). ASPLOS 2010.
- **Hellerstein, J. M., & Alvaro, P.** (2020). *Keeping CALM: When Distributed Consistency is Easy*. Communications of the ACM 63(9).
- **Lahav, O., Vafeiadis, V., Kang, J., Hur, C.-K., & Dreyer, D.** (2017). *Repairing Sequential Consistency in C/C++11* (RC11). PLDI 2017.
- **Reinking, A., Xie, N., de Moura, L., & Leijen, D.** (2021). *Perceus: Garbage Free Reference Counting with Reuse*. PLDI 2021.
