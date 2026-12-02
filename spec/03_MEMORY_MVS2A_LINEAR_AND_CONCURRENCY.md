> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md)

# 03 · Memory Model, MVS-2A, Linear Unwind & Multicore Async Concurrency

| Metadata Field | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-CLEAN-SPEC-03` |
| **Specification Version** | `Gift Core v1.0` (Clean Spec v1.0 SSOT) |
| **Normative Status** | `Normative` |
| **Scope** | Compiler mid-end (MemIR / Brandner 64-Loan NLL / Place Trie / Octagon), Perceus / Arena / `SecretArena` / `OrphanDmaTable` runtime, multicore parallel primitives, and the `PCT-d` deterministic concurrency scheduler |
| **Normative Language** | The keywords `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, and `MAY` in this document are to be interpreted as described in [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. MVS-2A Memory Model, Four-Axis Orthogonality Law, and Five-State Perceus Runtime

### 1.1 MVS-2A Semantic Foundation and Four-Axis Orthogonality Law

Gift Core v1.0 adopts **MVS-2A (Mutable Value Semantics — 2-Alias)** as its unified memory model:
1. **Logical Value Semantics**: Except for explicit strict linear resources ($\Box_1$) and controlled handles, all composite data structures behave as independent values at the surface semantic level.
2. **Physical Zero-Copy Reuse**: Through static uniqueness analysis and Perceus `reuse`, the compiler `MUST` lower logical value updates into $O(1)$ in-place mutations and memory-block reuse while preserving logical value semantics.
3. **No Implicit Shared Mutability**: The language `MUST NOT` expose implicit aliased mutable references.

Ownership, presence, cardinality, and physical aliasing obey the **Four-Axis Orthogonality Law** (mutually exclusive and collectively exhaustive):

| Orthogonal Axis | Value Domain | Checking Stage | Normative Types / IR | Independence Constraint |
| :--- | :--- | :--- | :--- | :--- |
| **1. Value Presence** | `{Absent, Present}` / `{OK, FAIL, CANCEL, HALT}` | Type & pattern exhaustiveness | `T?`, `Outcome4` | Independent of heap reference counts and container capacities |
| **2. Data Cardinality** | `0 <= len <= N` | Compile-time constant `N` + runtime capacity checks | `BoundedVec<T,N>`, `BoundedMap<K,V,N>`, `BoundedSet<T,N>`, `BoundedStr<N>` | Independent of resource multiplicity $q$ |
| **3. Resource Multiplicity ($q$)** | Semiring $\mathcal{Q} = \{0, 1, \omega\}$ | Static (type system + `PlaceTrie` + Wall 2 Gate 2) | `Erased` ($0$), `Linear` ($1$, $\Box_1$), `Unrestricted` ($\omega$) | $q=1$ resources are statically unique and never enter shared RC |
| **4. Physical Aliasing (`rc_word`)** | 5-state Perceus state machine | Static uniqueness lattice $\mathcal{U}$ + runtime `PerceusHeader` | Signed `rc_word: I64/I32` + `scoped_freeze_cnt: U16` | Applies exclusively to heap-allocated $q = \omega$ objects |

### 1.2 Five-State Monotonic Perceus State Machine, 32-Bit Saturation Law, and `FrozenShared`

Every Perceus-managed heap object header is fixed at **16 bytes on 64-bit targets** (`rc_word: I64 @0..8` + `scoped_freeze_cnt: U16 @8..10` + `hdr_flags: U16 @10..12` + `type_tag_or_vwt_idx: U32 @12..16`) and **8 bytes on 32-bit / `Wasm-Det` targets** (`rc_word: I32 @0..4` + `scoped_freeze_cnt: U16 @4..6` + `hdr_flags: U16 @6..8`). At every runtime instant, every Perceus heap object `MUST` inhabit exactly one of **5 mutually exclusive, exhaustive states**:

| State Name | Header Predicate | Concurrency & Atomicity Rules | Permitted In-Place Write / `reuse` / Transitions |
| :--- | :--- | :--- | :--- |
| **1. `LocalUniqueUnfrozen`** | `rc_word == 1 && scoped_freeze_cnt == 0` | Owned solely by creating thread; non-atomic arithmetic | **Sole** state permitting in-place mutation and `reuse`; allows `free_local -> Freed`, `inc_local`, `freeze_enter`, `escape_atomic`, `freeze_perm` |
| **2. `LocalSharedOrFrozen` (incl. `FrozenShared`)** | `rc_word >= 1 && (rc_word > 1 \|\| scoped_freeze_cnt > 0)` | Owned solely by creating thread; non-atomic arithmetic. Sub-state `FrozenShared` holds when `scoped_freeze_cnt > 0` | In-place mutation and `reuse` **forbidden**; `escape_atomic` and `freeze_perm` legal only when `scoped_freeze_cnt == 0`; `dec_local` when `rc_word == 1 && scoped_freeze_cnt > 0` `MUST` trigger `Outcome4::HALT` |
| **3. `EscapedAtomic`** | `RC_ATOMIC_SAT_LIMIT <= rc_word <= -1 && scoped_freeze_cnt == 0` | Shared across threads; true count `ref_count = -rc_word`. Clone uses `fetch_sub(1, Relaxed)`; drop uses `fetch_add(1, Release)` with an `Acquire` fence before freeing on `-1 -> 0` | In-place mutation, `reuse`, reverting to `rc_word > 0`, and direct absorption into `PureFrozen` are **forbidden**; `freeze_enter`/`freeze_exit` are no-ops |
| **4. `PureFrozen`** | `rc_word == 0 && scoped_freeze_cnt == 0` | Permanently read-only absorbing terminal state; clone, drop, and freeze enter/exit are zero-cost no-ops | All writes, `reuse`, and frees are **forbidden** (violations trigger `Outcome4::HALT`) |
| **5. `Freed` ($\bot_{\text{freed}}$)** | Reclaimed terminal state | Inaccessible memory block | Any subsequent access is `UseAfterDrop` / `DoubleDrop` and `MUST` trigger `Outcome4::HALT` |

- **Monotonic Transition Law & Freeze Blocking**: Only `(>0, f=0) -> (<0, 0)` (requiring `Send(T)`) and `(>0, f=0) -> (==0, 0)` (requiring `PureFrozen(T)`) are permitted. Attempting `escape_atomic`, `dec_local(r=1)`, `write`, or `reuse` while `scoped_freeze_cnt > 0` `MUST` deterministically trigger `Outcome4::HALT`. `(<0)` `MUST NOT` revert to `(>0)` or transition to `(==0)` (eliminating concurrent UAF).
- **Static Closure Theorem for `PureFrozen(T)`**: Corresponding to axis 5 in Spec `02` §5.1, `PureFrozen(T)` holds iff **`Send(T) ∧ !HasLinear(T) ∧ !HasArena(T) ∧ !HasInteriorMut(T) ∧ !HasFinalizer(T)`**. Generic paths prior to monomorphization and across `.so` VWT boundaries `MUST` require `T by PureFrozen`; violations emit **`E-MEM-PUREFROZEN-VIOLATION`**.
- **32-Bit and 64-Bit Saturation Overflow Protection (No Silent Wrap or Atomic Immortalization)**:
  - Define **`RC_ATOMIC_SAT_LIMIT_32 = I32::MIN / 2 = -1_073_741_824`** (32-bit / `Wasm-Det`) and **`RC_ATOMIC_SAT_LIMIT_64 = I64::MIN / 2`** (64-bit).
  - When the non-atomic local count reaches `I_MAX`: if `PureFrozen(T) && scoped_freeze_cnt == 0`, transition to `PureFrozen (0, 0)`; otherwise deterministically trigger `Outcome4::HALT`.
  - When the atomic negative range reaches `RC_ATOMIC_SAT_LIMIT`: `MUST` trigger `Outcome4::HALT` directly; silent wrap-around and immortalizing a saturated `EscapedAtomic` object into `PureFrozen` are strictly forbidden.
  - Calling `freeze_enter` at `scoped_freeze_cnt == U16::MAX` or `freeze_exit` at `0` `MUST` deterministically trigger `Outcome4::HALT` (never silently saturating to permanent freeze).

### 1.3 Scoped Read-Only Sharing: `FrozenView<T>` and `scoped_freeze_cnt`

1. **Second-Class Non-Escaping Discipline**: `FrozenView<T>` is strictly constrained to its lexical scope and NLL borrow region and `MUST NOT` be stored in heap containers, static storage, persisted continuation frames, or returned as a value (violations emit **`E-MEM-VIEW-ESCAPE`**).
2. **Scoped Freeze Counter `scoped_freeze_cnt: U16`**: Constructing `FrozenView<T>` `MUST` satisfy `!HasInteriorMut(T)` (else **`E-MEM-FROZENVIEW-INTERIORMUT`**), and cross-thread `Fork-Join` borrows additionally require `Send(T)`. Creating `FrozenView<T>` on an object with `rc_word > 0` increments `scoped_freeze_cnt` by `+1` (entering `FrozenShared`) and decrements by `-1` at the NLL borrow end point. During cross-`Fork-Join` read-only sharing: if `rc_word > 0`, the parent thread holds `scoped_freeze_cnt >= 1` before forking (blocking `(>0)->(<0)`), and child threads `MUST NOT` write the object header; if already `rc_word <= 0`, increment/decrement is a no-op. Disjoint inline subfield writes (e.g., taking `FrozenView` on `x.a` while exclusively mutating `x.b`) are statically proved disjoint by Place Trie and bypass whole-object `scoped_freeze_cnt` blocking.

### 1.4 `never: CowClone`, Uniqueness Lattice $\mathcal{U}$, and Deep-Uniqueness Zero-Promotion Law

1. **Zero Silent Copy Contract**: A module or function may declare **`never: CowClone`** (equivalent to **`within CowClone(0) { ... }`**); Zone A enforces this implicitly by default. Zone A may mutate statically unique Perceus values passed in from outside, but `MUST NOT` perform heap allocations (`OpCode::Alloc`) or implicit `CowClone`.
2. **Uniqueness Abstract Lattice $\mathcal{U}$**: $\mathcal{U} = \{\bot, \mathbf{Unique}_1, \mathbf{Shared}_\omega\}$, with $\bot \sqsubseteq \mathbf{Unique}_1 \sqsubseteq \mathbf{Shared}_\omega$.
3. **Deep-Uniqueness Zero-Promotion Law**: The effective uniqueness of path $p = x.f_1.\dots.f_k$ is $\mathcal{U}_{\text{eff}}(p) = \bigsqcup_{i=0}^{k} \mathcal{U}(x.f_1.\dots.f_i)$. When $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$ under `never: CowClone`, the compiler `MUST NOT` auto-insert `CowClone` to promote shared to unique, and `MUST` reject compilation with **`E-MEM-PROMOTE-FORBIDDEN`**.

### 1.5 Four Mutually Exclusive Allocation Domains and Zone A 16 KiB Static Stack Ceiling

Every memory allocation in Gift Core v1.0 `MUST` belong to exactly one of **4 mutually exclusive, exhaustive allocation domains**:

1. **Domain 1 — Inline Stack Domain (`BoundedVec<T,N>`, `BoundedMap<K,V,N>`, `BoundedSet<T,N>`, `BoundedStr<N>`, scalars, and aggregates)**: Zero heap allocation; permitted in Zones A/B/C. Out-of-capacity insertion on `Bounded*` `MUST` fail closed returning an error (never silently clamping indices), and failed bulk appends `MUST` remain atomic with no partial mutation. `Bounded*` containers holding linear elements (`HasLinear(T)`) `MUST NOT` silently drop elements via `clear`/`truncate`, and must be drained via explicit linear-consumption APIs.
2. **Domain 2 — Perceus Managed Heap Domain**: Obeys the §1.2 five-state `rc_word` state machine; heap allocation is restricted to Zones B/C (Zone B may enable a zero-heap lexical stack fast path as a semantics-preserving optimization when escape analysis proves non-escape within stack budget).
3. **Domain 3 — Generational & Frozen-Topology Arena Domain (`GenerationalArena` / `FrozenTopologyArena`)**: Strictly for non-secret data (never `Secret<T>`), backing handle-addressed graphs/ECS/parallel compute in Zones B/C. When a free slot's generation reaches `U32::MAX`, the slot `MUST` be permanently retired rather than blocking the free list; entering `Disjoint Fork-Join` freezes topology via lexical `FrozenTopologyArena`.
4. **Domain 4 — Constant-Time Secret Pool (`SecretArena`)**: The **sole legal container** for heap-backed `Secret<T>` storage across all zones (see §4.3).

**Zone A 16 KiB Static Stack Ceiling (`E-MEM-STACK-BOUND`)**:
Define $\mathrm{ZONE\_A\_STACK\_CEILING} = \min(16{,}384,\; \text{target.thread\_stack\_bytes} / 4)$ (16 KiB default and embedded Zone A ceiling, with conservative frame overhead $\mathrm{FRAME\_OVERHEAD} = 64\text{ B}$):

$$\mathrm{FrameBytes}(f) = \mathrm{FRAME\_OVERHEAD} + \sum_{s \in \mathrm{StackSlots}(f)} \mathrm{align\_up}(\mathrm{size\_of}(T_s),\; \mathrm{align\_of}(T_s))$$

$$\mathrm{CumStack}(f) = \mathrm{FrameBytes}(f) + \max_{g \in \mathrm{Callees}(f)} \mathrm{CumStack}(g)$$

For every Zone A function $f$:
- `MUST` statically satisfy $\mathrm{CumStack}(f) \le \mathrm{ZONE\_A\_STACK\_CEILING}$, else compilation fails with **`E-MEM-STACK-BOUND`**;
- Any Zone A call-graph cycle not proved tail-call eliminated (`OpCode::TailCall`) `MUST` emit **`E-MEM-STACK-BOUND`** (alongside structural termination error **`E-EFF-NONTERM`**);
- All zero-sized types (`ZstErased`, `ZstImmortal`, `ZstFinalized`, `ZstLinear`) `MUST` contribute exactly **`0 B`** to internal stack-frame accounting.

## 2. Strict Linear Resources ($\Box_1$), Early-Exit Tiers, and Static NLL Unwind

### 2.1 Three-Tier Early-Exit Unwind Hierarchy for Strict Linear Resources ($\Box_1$)

| Tier | Applicable Regions | Early-Exit Legality | Cleanup / Rollback Constraints & Static Proof Obligations |
| :--- | :--- | :--- | :--- |
| **`Tier L-Strict`** | Zone A default core; critical protocol blocks declaring `never: EarlyExit` | **All early exits forbidden** | Whenever an unconsumed $\Box_1$ resource is live, any early-exit path (`?` / `break` / `continue`) that does not first explicitly consume it `MUST` be rejected at compile time (**`E-MEM-LINEAR-EARLY-EXIT`**) |
| **`Tier L-Iso`** | Zone A sync-permitted blocks; Zone B pure synchronous logic | Synchronous early exit permitted | Every live $\Box_1$ resource `MUST` supply a statically verified **total, synchronous, non-blocking, zero-heap, zero-external-I/O** cleanup primitive; the compiler statically emits deterministic LIFO cleanup blocks |
| **`Tier L-Adj`** | Zone B persisted-effect regions; Zone C async/concurrent regions | Async early exit & cancellation permitted | Resource cleanup spanning async suspension points or external side effects lowers into adjoint compensation frames pushed onto `CausalFrame`; on early exit or cancel, compensation `MUST` execute and drain in strict LIFO order |

> **Exact Mapping to Spec `04` `UpqNode.meta.UnwindTier`**: `Tier L-Strict` $\leftrightarrow$ `NoUnwind (00)`, `Tier L-Iso` $\leftrightarrow$ `TypedErr (01)`, `Tier L-Adj` $\leftrightarrow$ `BoundedAbort (10)` (with `UnwindEdge` side table), Zone C FFI Firewall $\leftrightarrow$ `HostPanic (11)`.

### 2.2 Complete 5-State `InitState` Lattice, `PlaceTrie`, and Brandner 64-Loan NLL Overflow Rules

1. **Complete 5-State `InitState` (2-Bit Lattice + Orthogonal Structural Decomposition Axis)**:
   Each `PlaceTrie` node tracks two strictly orthogonal fields: a 2-bit initialization lattice $(I_{\text{may}}, U_{\text{may}}) \in \{0,1\}^2$ (joined by bitwise OR; `I_may = bit 0 (0b01)`, `U_may = bit 1 (0b10)`) and a Boolean structural decomposition flag `partial_moved: Bool` (true iff heterogeneous child nodes exist), yielding **5 mutually exclusive, exhaustive observable node states**:
   - **`BOTTOM (0b00, partial_moved=false)`**: unreachable control-flow state (lattice join identity $\bot \sqcup x = x$, preventing dead `Trap`/`Return` paths from polluting joins);
   - **`INIT (0b01, partial_moved=false)`**: definitely initialized ($I_{\text{may}}=1, U_{\text{may}}=0$);
   - **`UNINIT (0b10, partial_moved=false)`**: definitely uninitialized or wholly moved out ($I_{\text{may}}=0, U_{\text{may}}=1$); diagnostic provenance `UninitReason { NeverInitialized, MovedOut }` is stored orthogonally to lattice joins so `UNINIT(NeverInitialized) ⊔ UNINIT(MovedOut) == UNINIT` (never spuriously promoted to partial move);
   - **`MAYBE (0b11, partial_moved=false)`**: conditionally initialized due to control-flow branching ($I_{\text{may}}=1, U_{\text{may}}=1$); emits **`E-MEM-LINEAR-SPLIT-STATE`** for `Tier L-Strict` and Zone A strict $\Box_1$ resources, and allocates a 1-bit stack Drop Flag for ordinary values and `Tier L-Iso`/`L-Adj` $\Box_1$ resources;
   - **`PARTIAL_MOVED (0b11, partial_moved=true)`**: aggregate has heterogeneous children (at least one initialized and at least one uninitialized/moved out); destruction `MUST` recurse to leaf nodes.

   | `a \ b` | `BOTTOM (00)` | `INIT (01)` | `UNINIT (10)` | `MAYBE (11)` |
   | :--- | :---: | :---: | :---: | :---: |
   | **`BOTTOM (00)`** | `BOTTOM` | `INIT` | `UNINIT` | `MAYBE` |
   | **`INIT (01)`** | `INIT` | `INIT` | `MAYBE` | `MAYBE` |
   | **`UNINIT (10)`** | `UNINIT` | `MAYBE` | `UNINIT` | `MAYBE` |
   | **`MAYBE (11)`** | `MAYBE` | `MAYBE` | `MAYBE` | `MAYBE` |

2. **Brandner 64-Loan NLL Fast Path and 1024-Loan Deterministic Spill Rule**:
   - **Single Borrow Checker**: Function-level global CFG dataflow NLL is the sole source of truth for all borrow conflicts and budget checks; parallel per-basic-block reset checkers are forbidden.
   - **64-Loan Fast Path & Inline `[u64; 16]` Spill**: Active borrow set `LoanSet` uses a single 64-bit word bitmap `Fast(u64)` for `0..64` active loans ($O(1)$ bitops); beyond 64 loans it spills deterministically to a zero-heap inline 128B bitset `Spilled([u64; 16])` with a hard per-function cap **`MAX_LOANS_PER_FN = 1024`** (overflow emits **`E-MEM-LOAN-LIMIT`**).
   - **Three Disjoint Borrow Kinds & Holder-Move Kill**: `BorrowKind` is strictly `{Shared, Mut, FrozenView}`; moving or overwriting a local holding a borrow `MUST` include its held loans in `LoanKill(s)`.
   - **Coupled Dataflow Equations**:
     $$\text{LoanLiveIn}(s) = \text{LoanGen}(s) \cup (\text{LoanLiveOut}(s) \setminus \text{LoanKill}(s)), \qquad \text{InitIn}(s, p) = \bigsqcup_{r \in \text{pred}(s)} \text{InitOut}(r, p)$$
     If active loan $\ell$ borrows path $q$ and $p$ prefix-overlaps $q$, then $\text{InitIn}(s, q) = \text{INIT}$ `MUST` hold and $s$ `MUST NOT` transition $p$ to `UNINIT` (**`E-MEM-MOVE-WHILE-BORROWED`**); failed disjointness emits **`E-MEM-DISJOINT-FAIL`**.
   - **Critical Edge Splitting**: Prior to emitting Perceus `Dec`/`Drop`, any critical edge $u \to v$ with `out_deg(u) > 1 && in_deg(v) > 1` `MUST` be split by inserting a synthetic empty block $u \to w \to v$ to prevent erroneous drops on untaken branches.
   - **Partial Moves, Index Move Ban & Loop Back-Edges**:
     - Moving struct subpath $p.f$ sets it to `UNINIT(MovedOut)` and recomputes ancestors (if all siblings are `UNINIT`/`BOTTOM`, the ancestor degrades to `UNINIT`; otherwise `partial_moved = true`). Writing $p.f$ restores `INIT`, clearing `partial_moved` once all direct children are `INIT`.
     - **Abstract Index Move Ban**: Moving out of an abstract array projection `ProjElem::Index` (`a[*]`) without replacement is forbidden (preventing leaking sibling elements `a[1..n]`).
     - **Loop Back-Edges**: Least fixed point across back-edges $u \to h$: if a moved-out place is not reinitialized before the back-edge and is subsequently read or is $\Box_1$, emit **`E-MEM-PARTIAL-LOOP`**; cross-iteration borrow conflicts emit **`E-MEM-LOOP-BORROW-CONFLICT`**.
   - **Two-Tier Borrow Analysis Stratification**: Tier 1 Brandner NLL (`Fast(u64)` + `Spilled([u64; 16])`) is mandatory in v1.0; any future Tier 2 path-sensitive refinement (Polonius-style) may act only as a more permissive fallback and `MUST NOT` weaken Tier 1 soundness or exceed `MAX_LOANS_PER_FN = 1024`.

### 2.3 Five Drop Obligation Classes, Static Leaf Drop Set $R(s, p)$, and `perceus_free_shell`

At any cleanup point $s$ (including explicit `OpCode::Drop` / `OpCode::DropReuse` on a `PARTIAL_MOVED` place, which `MUST` free live leaves and transition the place to `UNINIT` rather than misdiagnosing explicit `Drop` as an illegal read), each `PlaceTrie` node yields one of **5 mutually exclusive drop obligations**:
1. **`NoOp`**: `state ∈ {BOTTOM, UNINIT}` and `!partial_moved`;
2. **`Static`**: `state == INIT` and `!partial_moved` (drop whole `p`);
3. **`Conditional`**: `state == MAYBE` and `!partial_moved` (1-bit stack Drop Flag conditional drop; multi-variant enum payload joins `e@Tag0` vs. `e@Tag1` `MUST` emit discriminant-based **`EnumDiscriminant`** drops rather than two separate flags);
4. **`PartialDecomposed`**: `partial_moved == true`; recursively emits drop obligations for all live children in reverse declaration order (LIFO), followed immediately by **`FreeShell` (`perceus_free_shell(p)`)** if `p` is a Perceus heap container shell;
5. **`RejectFrozen`**: rejects release when `state.i_may()` and target `scoped_freeze_cnt > 0` (triggers `Outcome4::HALT` at runtime).

$$R(s, p) = \begin{cases} \varnothing & \text{if } \text{Init}(s, p) \in \{\text{UNINIT},\text{BOTTOM}\} \land \neg\text{PartialMoved}(s, p) \\ \{p\} & \text{if } \text{Init}(s, p) = \text{INIT} \land \neg\text{PartialMoved}(s, p) \\ \text{cond\_drop}(\text{flag}(p), p) & \text{if } \text{Init}(s, p) = \text{MAYBE} \land \neg\text{PartialMoved}(s, p) \\ \bigcup_{f \in \text{fields}(p)} R(s, p.f) \;\Vert\; [\text{FreeShell}(p)\text{ if heap shell}] & \text{if } \text{PartialMoved}(s, p) \end{cases}$$

Before partially moving out of a Perceus heap container, the object `MUST` be in `LocalUniqueUnfrozen` (static $\mathcal{U}_{\text{eff}}(p)=\mathbf{Unique}_1$ under `never: CowClone`, or dynamic uniqueness check + `CowClone` shell split in Zones B/C). `perceus_free_shell(p)` safely reclaims the shell memory block only when `rc_word == 1 && scoped_freeze_cnt == 0` or `rc_word == -1` (after an `Acquire` fence), and `MUST NOT` double-drop already moved-out fields.

### 2.4 100% Deterministic LIFO Drop Order and `SuppressedCleanupRing<4>`

- Local bindings within a block and aggregate fields `MUST` be dropped in strict reverse initialization/declaration order (LIFO).
- When a primary path already carries primary error $E_{\text{primary}}$ and the LIFO cleanup chain yields a secondary error, the runtime `MUST NOT` overwrite $E_{\text{primary}}$ or abort; it `MUST` record the secondary error into **`SuppressedCleanupRing<4>`** attached to `CausalFrame` (Head-Pinned policy: the first 4 secondary errors are permanently pinned in `entries[0..4]`, and subsequent ones saturatingly increment `overflow_count: U32`).

## 3. Zero-`Pin` Linear Completion Async I/O (`BufLease<S, N>` Four-State DMA Lifecycle)

Gift Core v1.0 completely eliminates `Pin` and self-referential state machines. All completion-based async I/O (Linux `io_uring` / Windows `IOCP`) uses the strict linear type ($\Box_1$) **`BufLease<S, N>`** (static capacity bound `N: U64`, type-level state `S ∈ {Idle, Submitted, Completed}`), whose physical DMA buffer obeys **4 mutually exclusive, exhaustive lifecycle states**:

| DMA Lifecycle State | Type / Runtime Structure | Ownership | Permitted Operations & Legal Transitions |
| :--- | :--- | :--- | :--- |
| **1. `Owned`** | `BufLease<Idle, N>` or `BufLease<Completed, N>` | Exclusive user-space linear ownership ($q=1$) | Safe buffer read/write, reset to `Idle`, return to pool, or transition to `InFlight` via `submit` |
| **2. `InFlight`** | `IoFlight<N>` (wraps `BufLease<Submitted, N>`) | Exclusive kernel DMA ownership (`Tier L-Adj` only) | Zero user-space raw pointer/slice access; harvesting terminal CQE -> `Owned` (`Completed`); cancel/timeout -> `Orphaned` |
| **3. `Orphaned`** | `(op_token, meta)` entry in `OrphanDmaTable` | Kernel cancel-in-flight escrow | Freeing buffer strictly forbidden; task registers in $O(1)$, submits kernel async cancel (`IORING_OP_ASYNC_CANCEL` / `CancelIoEx`), and exits deterministically; only terminal CQE -> `Reclaimed` |
| **4. `Reclaimed`** | Detached and returned to Perceus buffer pool (or kernel exit reclaim) | Buffer pool / OS kernel | Terminal state (entered only upon observing a terminal CQE without `IORING_CQE_F_MORE`, or upon `SIGTERM` `_exit(0)` after kernel `do_exit()` synchronously drains all in-flight DMA) |

1. **Exclusive Kernel Handoff on `Submit` (Forbidden in `Tier L-Strict`)**: Submission consumes `BufLease<Idle, N>` by value and returns `IoFlight<N>` with an effect row strictly classified as `Tier L-Adj` (holding an in-flight `IoFlight<N>` inside `Tier L-Strict`/`NoUnwind` is forbidden and emits **`E-MEM-DMA-TIER-VIOLATION`**).
2. **`OrphanDmaTable` Cancellation Escrow**: On task cancellation or timeout, the runtime `MUST NOT` free an in-flight buffer; it `MUST` register `(op_token, meta)` in **`OrphanDmaTable`** in $O(1)$ time and submit kernel async cancellation, allowing the cancelled task to exit deterministically.
3. **Sole Terminal-CQE Reclamation Law**: A buffer may leave `InFlight` / `Orphaned` only once the event loop reaps the terminal CQE for `op_token` (without `IORING_CQE_F_MORE`, confirming the kernel has released all DMA references). On the `SIGTERM` shutdown path (see Spec `05` §5.3), after `Ring_Wal` completes `fdatasync`, `_exit(0)` enters kernel `do_exit()`, which synchronously cancels and awaits all process `io_uring`/IOCP DMA before reclaiming page tables—fully compatible with `LEAK_ON_EXIT + _exit(0)` with zero DMA UAF risk.

## 4. True Multicore `Disjoint Fork-Join`, Weak Memory Orderings, and `SecretArena` Quiescent Zeroization

### 4.1 Octagon Disjointness Proofs, Cache-Line Alignment, and `Arena` Topology Freezing

1. **Octagon Disjointness Proofs**: For $m$ parallel branches accessing slice ranges $[l_i, r_i)$, the compiler uses the Octagon domain to statically prove bounds safety $0 \le l_i \le r_i \le \text{len}(A)$ and pairwise disjointness $(r_i \le l_j) \lor (r_j \le l_i)$; failure emits **`E-MEM-DISJOINT-FAIL`**.
2. **Cache-Line Alignment Against False Sharing**: Per-core accumulators and shard metadata `MUST` align to `CACHE_LINE_SIZE` (64B on x86_64/standard ARM64, 128B on wide-line platforms); static detection of cross-branch writes to the same cache line emits **`W-MEM-FALSE-SHARING`**.
3. **`Arena` Topology Freezing**: Entering a parallel region imposes a lexical `FrozenTopologyArena<T>` scope (forbidding `alloc`/`dealloc`/`reset`), providing **`split_slots_mut`** (disjoint contiguous range splitting) and **`with_disjoint_mut`** (exclusive mutable borrows after verifying uniqueness of discrete handle slots).
4. **Zone A Fixed Binary-Tree Float Reduction**: Parallel `F32`/`F64` reductions `MUST` follow a fixed balanced binary-tree association topology determined solely by input indices, guaranteeing bit-exact identity across any core count.
5. **Fork-Join Deterministic `Outcome4` Merge Lattice, Safepoint Cooperative Cancellation & Linear Payload Cleanup**: Parallel regions `MUST NOT` capture external scalar $q=1$ resources by value or split a single `BufLease<S, N>` across branches (**`E-MEM-PAR-LINEAR-CAPTURE`**); all child tasks `MUST` insert cooperative safepoint polls and Zone C `MUST NOT` execute uninterruptible blocking FFI (**`E-MEM-FORK-UNINTERRUPTIBLE-FFI`**). After all $m$ branches join (handing off any in-flight `IoFlight<N>` to `OrphanDmaTable`), outcomes are merged across static branch indices `0..m-1` under `HALT(3) > CANCEL(2) > FAIL(1) > OK(0)`, choosing the lowest index at the highest severity as `E_primary` and recording remaining non-`OK` outcomes in `SuppressedCleanupRing<4>`. If the merged outcome is non-`OK`, linear return payloads of all `OK` branches are cleaned up in reverse index order `m-1..0` (if any branch returns a `Tier L-Strict` `ZstLinear` lacking a cleanup primitive, all sibling branches `MUST` be statically proved free of `FAIL`/`CANCEL`/`HALT`; else **`E-MEM-FORK-LINEAR-UNRECOVERABLE`**).

### 4.2 Hardware Hard Boundaries on Weak Memory Orderings

- **No Raw Atomics in Zone A**: Zone A `MUST NOT` contain any raw atomic variables, atomic RMWs, or memory fences (violations emit **`E-MEM-ATOMIC-ZONE`**).
- **Minimal Legal Ordering Set for Zone B `port Atomic`**: Cross-thread atomic operations are permitted solely via `port Atomic` with memory orderings strictly restricted to **`{Acquire, Release, AcqRel, SeqCst}`**.
- **Hard Bans**: `Consume` ordering is permanently forbidden, and exposing raw `Relaxed` ordering for cross-thread synchronization at the language level is permanently forbidden (violations emit **`E-MEM-ORDERING-ILLEGAL`**).

### 4.3 `SecretArena` Four-State Quiescent Fence and Anti-DSE Zeroization

`SecretArena` is the sole legal container for heap-backed `Secret<T>` buffers (`GenerationalArena` `MUST NOT` store secrets). Each secret slot uses a 64-bit generational handle **`SecretSlotId { index, generation }`** to defeat ABA and post-zeroization reads, tracks exact valid byte length `used_len` (preventing trailing zero-pad leakage) and per-slot reader count `slot_readers`, and strictly follows a **4-state slot state machine**:

| Slot State | `in_use` | `slot_readers` | Legal Transitions & Rejection Rules |
| :--- | :---: | :---: | :--- |
| **`Free(gen)`** | `false` | `0` | `alloc_secret` (**must check `!shutting_down` and `gen < U64::MAX` under mutex**) -> `Live(gen + 1, used_len)` |
| **`Live(gen, len)`** | `true` | `0` | `enter_ct_read(id)` (must verify `in_use && generation == id.generation`) -> `Reading(gen, len, 1)`; `zeroize_slot(id)` -> `Free(gen)`; `quiesce_and_zeroize_all` -> `ShutdownZeroed` |
| **`Reading(gen, len, k > 0)`** | `true` | `k` | `enter_ct_read` -> `Reading(gen, len, k + 1)`; drop of read guard -> `Reading(k - 1)` or `Live`; `zeroize_slot` returns an active-reader rejection error (without blocking unrelated slots) |
| **`ShutdownZeroed`** | `false` | `0` | Absorbing terminal state: awaits the global `ACTIVE_CT_LEASES == 0` quiescent fence and zeroizes all slots; all subsequent `alloc_secret`/`enter_ct_read` calls fail closed |

**Anti-DSE Zeroization Fidelity Law**:
- **Native `.text.gift_ct` Backends**: `MUST` overwrite the entire slot buffer byte-by-byte using volatile writes (`write_volatile`) immediately followed by `OpaqueMemoryBarrier()`, paired with `mlock` / `MADV_DONTDUMP` / `PROT_NONE` guard pages, and await `ACTIVE_CT_LEASES == 0` to zeroize the full pool before `_exit(0)`.
- **Safe Rust Managed Runtime (`#![forbid(unsafe_code)]`)**: After overwriting the entire slot, `MUST` invoke `black_box(&mut *slice)` followed immediately by `compiler_fence(Ordering::SeqCst)` to inhibit compile-time dead-store elimination; this specification explicitly distinguishes this software-level zeroization boundary from native `.text.gift_ct` hardware-level protections.

## 5. `CausalFrame` Single-Step Pure Transition Equation and `PCT-d` Deterministic Concurrency

### 5.1 `CausalFrame` Single-Step Pure Transition Equation

All Zone B/C structured-concurrency tasks advance within a serializable `CausalFrame` context obeying a deterministic pure-function transition equation:

$$\text{step} : (\text{CausalFrame},\; \text{Event}) \longrightarrow (\text{CausalFrame}',\; [\text{EffectCmd}],\; \text{Outcome4})$$

Each frame carries `task_id: U64`, `epoch_id: U64`, `logical_clock: U64`, `rng_state: ChaCha12State`, `suppressed: SuppressedCleanupRing<4>`, and a 32B `causal_hash_blake3`. Any two machines starting from the same `GSP2` snapshot and executing $\text{step}$ over the same `GFTREC01` event sequence `MUST` produce bit-identical `CausalFrame'` and `causal_hash_blake3`.

### 5.2 `PCT-d` Deterministic Concurrency Testing Scheduler

Under `port Sim` Deterministic Simulation Testing (DST), the concurrency scheduler defaults to the priority-change-depth-$d$ **`PCT-d` (Probabilistic Concurrency Testing)** algorithm:
- Given a deterministic seed and depth parameter $d$ (default $d = 3$), the scheduler assigns deterministic initial priorities to all tasks and lowers the highest-priority task's priority at $d - 1$ deterministically chosen scheduling points;
- Guarantees a quantifiable theoretical discovery probability lower bound $\ge 1 / (n \cdot k^{d-1})$ for concurrency bugs of depth at most $d$, and automatically shrinks any discovered deadlock or race via `ddmin_dst` into `tests/regressions/*.gftr`.
