# 112. Class B Swappable Internals (Track B10): Pass-5 Signed Causal DAG UI (`std.ui`), Local-First Offline Sync & Edge Client Architecture (Gift v1.5 / v2.0)

> **Document ID:** `112_CLASS_B_PASS5_CAUSAL_UI_LOCAL_FIRST_SYNC_AND_EDGE_CLIENT.md`  
> **Milestone:** M43 — Class B Swappable Internals, Track B10 (**Pure Design Only — Zero Implementation Code**)  
> **Target Release Window:** Gift v1.5 (Pass-5 Causal UI + WasmGC/DOM/Taffy+Vello + Local-First Tier 1/2) $\to$ Gift v2.0 (Full Tier 3 Edge Sync + Mobile Native + Offline `GFTREC01` Replay)  
> **Classification:** **Class B — Swappable Post-v1.0 Subsystem** (built strictly atop Frozen Class A v1.0 `design`, `effect`, `spec`, `TenantCap<'t>`, `GFI1 v2`, and `WasmGC`/`wasm32-wasip2` targets)  
> **Constitutional Budget:** **`+0` global keywords** (frozen at 30), **`+0` `@` tokens** (`0`), **`+0` EBNF productions** (frozen at 169 LL(2)), **`+0 LOC` Wall 2 `{syn, sha2}` TCB**  
> **Normative Frozen Class A Upstream Anchors:**  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Permanent 25-Point Supreme Audit Constitution)  
> - `20_GOD_TIER_CORE_CALCULUS_LAMBDA_GIFT_V2.md` & `91_FORMAL_CORE_LAMBDA_GIFT_SMALL_STEP_SEMANTICS.md` (Core $\lambda_{\text{Gift}}$, 3-Zone stratification A/B/C, Seams S1–S5, 4-Way Outcome lattice)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` & `79_V1_LOCK_PUBLIC_API_SEMVER_AND_BINARY_COMPAT_CONTRACT.md` (Frozen 208-byte `GFI1 v2` header, TLV `0x0001`–`0x0005`, `schema_fp`, SemVer diffing)  
> - `76_V1_LOCK_CLOSURE_CAPTURE_AND_ESCAPING_SEMANTICS.md` & `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (MVS-2A Pass 4.1–4.6, Last-Use Move, `CowArc`, `PARAM_FLAG_ESCAPING`, `PTR=4` stack bound)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Axiom A2 cross-epoch migration, `E2` 3-way idempotency/fencing, CALM sealed lattices, `GFTREC01` replay)  
> - `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` & `102_FORMAL_QUERY_ALGEBRA_RELPLAN_AND_RLS_ISOLATION_PROOF.md` (Mode-3 IFC, `Secret<T>`/`Untrusted<T>`, Rank-2 `'t`-branded `TenantCap<'t>` & RLS isolation)

---

## 0. Executive Summary & Frozen Class A vs. Swappable Class B Contract

Modern full-stack web and mobile architectures suffer from four chronic structural fractures:
1. **Reactive Graph Bloat & Split-Brain UI State:** Framework signals/hooks (`useState`, `useEffect`, VDOM diffing) mix ephemeral widget state (caret, IME composition, scroll) with domain state, causing $O(N)$ re-render cascades, lost user drafts on server rejection, and scroll jitter.
2. **Stale-UI Double-Submit & TOCTOU Races:** Asynchronous button clicks race against in-flight mutations and stale client views, producing duplicate charges, phantom state transitions, and unreplayable frontend Heisenbugs.
3. **Client/Server Logic Duplication & Offline Fragility:** Business rules are implemented once in backend code and re-implemented imperfectly in frontend TypeScript/Swift/Kotlin for optimistic UI, diverging immediately when offline edits reconnect and collide.
4. **Schema & Authz Codegen Drift:** OpenAPI, GraphQL, and manual DTO mappers duplicate backend types, validation rules, and authorization predicates, silently drifting across rolling deployments or leaking sensitive fields (`Secret<T>`) to client bundles.

**Track B10 resolves all four fractures without touching a single frozen Class A v1.0 rule.** By treating the UI renderer (`std.ui`), the Pass-5 Signed Causal DAG compiler pass, the Local-First Sync Engine (`std.sync`), and the WasmGC/Native edge hosts as **Class B swappable internals**, Gift achieves:
- **$O(\text{viewport})$ field-granular reactive rendering** with zero `useState`/`Signal` primitives, zero JSX, and zero escaping closure allocations.
- **Cryptographic causal-order verification** on every user `Proposal`, mathematically eliminating stale-tab double-submit and out-of-order replay bugs.
- **0ms optimistic local-first UX** by running the **exact same Zone A `design` transition core (`core_m0`)** on both edge/client (WasmGC / `wasm32-wasip2` / Mobile `#![no_std]`) and server, paired with a deterministic **3-Tier Desync Reconciliation Protocol**.
- **Zero-drift full-stack type, `spec`, and `TenantCap<'t>` continuity** driven directly from frozen `GFI1 v2` binary manifests (`0x0001`–`0x0005`), requiring zero OpenAPI/GraphQL codegen.

### 0.1 Class A (Frozen v1.0) vs. Class B (Swappable v1.5/v2.0) Boundary Matrix

| Architectural Plane | Frozen Class A v1.0 Foundation (Immutable) | Swappable Class B Track B10 Layer (v1.5 / v2.0) |
| :--- | :--- | :--- |
| **Surface Syntax & Grammar** | 8 orthogonal LL(1)/LL(2) constructs (`use`, `type`, `design`, `fn`, `effect`, `handle`, `rule`/`spec`, `decide`); 30 keywords; `0` `@` tokens. | Zero syntax additions. All UI and sync primitives live in L2 `std.ui` and `std.sync` modules using ordinary fluent value semantics. |
| **Ownership & Memory** | MVS-2A (`L1-MemIR` Pass 4.1–4.6), Last-Use Move, `CowArc`, `NonEsc`/`Esc` closures, `PTR=4` 16 KiB `core_m0` stack bound. | Pass-5 Signed Causal DAG lowering (Zone C), in-place `Style` bitmask mutation via Pass 4.3, WasmGC struct/array lowering for `UiNode` trees. |
| **Zone Stratification & Seams** | Zone A (5 irreducible triggers), Zone B (opt-in), Zone C (free); Seams S1–S5 (`Untrusted<T>` ingress, zero `Cap` in Zone C, immutable `view` A$\to$C). | 3-Tier UI state stratification mapping Tier 1 $\to$ L4 host, Tier 2 $\to$ Zone C `design`, Tier 3 $\to$ Zone A/B `view[DomainState]`. |
| **Distributed & Offline Math** | Axiom A2 `PersistedCps`, 3-way `E2` outbox/fencing (`IdempotentE2`/`ReconcilableE2`/`OpaqueNonIdempotentE2`), `std.calm` sealed ACI lattices. | `LocalOpLog` speculative journal, 3-Tier Desync Reconciliation (CALM Fast-Forward $\to$ Deterministic `design` Rebase $\to$ `E2`/Semantic Conflict UI). |
| **Interface & Security Kernel** | `GFI1 v2` 208-byte header + TLV `0x0001`–`0x0005` (`schema_fp`), `Secret<T>` TINI non-interference, Rank-2 `TenantCap<'t>`, Wall 2 `{syn, sha2}` TCB. | `ClientViewSpec` projection from `GFI1 v2`, signed `ClientSessionAttestation` $\leftrightarrow$ server `TenantCap<'t>` bridge, `CausalProposalToken` verification. |

---

## 1. Pillar 1: Pass-5 Signed Causal DAG UI Architecture (`std.ui`)

Gift rejects both the React/VDOM full-tree re-execution model and the fine-grained mutable `Signal`/`useState` graph model. Instead, `std.ui` is a **pure, value-semantic, 3-tier stratified UI architecture** compiled by **Pass 5** of the Gift compiler (strictly downstream of MVS-2A Pass 4 and strictly outside Wall 2 TCB).

### 1.1 3-Tier Stratified UI State (Zero `useState`, Zero `Signal`)

Every byte of state in a Gift client application belongs to exactly one of three statically enforced tiers:

```text
┌────────────────────────────────────────────────────────────────────────────┐
│  TIER 3 — Zone A / Zone B Domain State (Authoritative or Optimistic Local) │
│  • Runs identical `core_m0` `design` transitions & `spec` invariants       │
│  • Crosses Seam S4 into UI strictly as zero-copy immutable `view[State]`   │
│  • Tagged with monotonic `(state_seq: u64, causal_digest: [u8; 32])`       │
└───────────────────────────────────┬────────────────────────────────────────┘
                                    │ Seam S4: Immutable `view[DomainState]`
                                    ▼ (Zero `Cap` crosses into UI — Seam S3)
┌────────────────────────────────────────────────────────────────────────────┐
│  TIER 2 — Zone C Local View `design` (Structural UI State)                 │
│  • Modal open/close, active tab, accordion, sort/filter, validation badges │
│  • Pure MVS-2A value semantics; 0ms SMT; 0 outbox writes; 0 `Cap`          │
│  • User text crosses L4 -> Zone C strictly as `Untrusted<Str>` (Seam S2)   │
└───────────────────────────────────┬────────────────────────────────────────┘
                                    │ Pass-5 Signed Causal DAG -> `PatchOp`
                                    ▼
┌────────────────────────────────────────────────────────────────────────────┐
│  TIER 1 — L4 Retained-Widget Ephemeral Host State (DOM or Taffy+Vello)     │
│  • Text caret/selection, IME composition buffer, `:hover`, `:focus`,       │
│    scroll offset, 120fps spring/GPU animations (`Ui.anim`)                 │
│  • ZERO Pass-5 DAG nodes, ZERO `gen-clock` ticks, ZERO Gift heap allocs    │
│  • Indexed strictly by `(WidgetPath, RowKey)` — NEVER by array index       │
└────────────────────────────────────────────────────────────────────────────┘
```

**Static Soundness Invariants of the 3-Tier Model:**
1. **Zero Authority Leakage (Seam S3):** A `std.ui` view function has effect row `with []` (pure) or `with [UiRead]`. It is statically incapable of holding `Db`, `Http`, `E2`, or `TenantCap<'t>`. Any domain mutation must be emitted as pure data (`Proposal`), which L4 routes to the Zone A/B `design` handler.
2. **Zero Ephemeral Graph Pollution:** High-frequency physical events (60–120Hz pointer movement, smooth scrolling, IME keystrokes before composition commit, spring physics) never wake the Pass-5 reactive DAG. L4 handles them natively in DOM/GPU/Taffy+Vello.
3. **Strict Taint Boundary (Seam S2):** Raw user inputs (text boxes, file pickers, clipboard pastes, URL query params) cross from L4 into Tier 2/3 strictly typed as `Untrusted<T>`. They cannot reach Zone A domain state without passing through a `verify()` / `spec`-discharged sanitization barrier.

### 1.2 Fine-Grained $O(\text{viewport})$ Field-Level Reactive Dependency Graph

Pass 5 statically compiles pure `std.ui` view functions into an acyclic **Signed Causal DAG** $G = (V, E, \tau)$ where each node $v \in V$ carries a deterministic revision stamp `changed_at: u64` and a structural content digest.

#### Field-Path Projections (`PosRead`)
Unlike coarse object subscriptions, Pass 5 performs static projection analysis over every `view[S]` parameter and records exact **field-path projections**:
$$\mathsf{ReadSet}(v) \subseteq \mathcal{P}\big(\{\mathsf{PosRead}(S::f_1::\dots::f_k)\}\big)$$
- A node reading `app.cart.total_cents` subscribes strictly to `PosRead(AppState::cart::total_cents)` — **never** to `PosRead(AppState)`.
- When an unrelated field updates (e.g., `app.notifications.unread_count` increments), the Salsa-style **red-green early cutoff** algorithm inspects only the dirty field paths; nodes whose `PosRead` paths have unchanged `(changed_at, CowArc ptr/version)` experience **0 re-evaluations**.
- **Signed Causal Edges:** Every DAG edge $(u \to v) \in E$ is tagged with a causal polarity (`Positive` read vs. `Barrier` cutoff) and a deterministic topological rank `topo_rank(v) : u32`, guaranteeing **glitch-free** single-pass evaluation: no node ever observes a half-updated state where `subtotal` reflects `state_seq = 42` while `tax` still reflects `state_seq = 41`.

#### $O(\text{viewport})$ Virtualized Lists & Broadcast-Predicate Isolation
To sustain 10,000+–1,000,000+ row collections at 120fps with bounded memory:
1. **Sync Windowing (`Ui.virtual_list`):** The L4 host reports `(viewport_start: u32, viewport_count: u32, overscan: u32)` (typically $K \approx 40\text{–}60$ visible slots) via `UiMsg::ViewportChanged`. The `row_fn` executes **synchronously** during Pass 5 strictly over `[viewport_start - overscan .. viewport_start + viewport_count + overscan]`:
   - Active DAG size is strictly **$O(\text{viewport})$**, independent of total dataset size $N$.
   - Because `row_fn` is synchronous (`PARAM_FLAG_ESCAPING = 0` in `GFI1 v2`), it uses **zero escaping closures** and **zero heap-allocated `Box<dyn Fn>`**, remaining 100% `L1-MemIR` sound.
2. **Broadcast-Predicate Early Cutoff (`Ui.virtual_list_with` / `Ui.memo`):** When rows depend on a shared broadcast scalar (e.g., `is_selected = (app.selected_id == row.id)`), naive tracking would re-run all $K \approx 60$ visible rows whenever `app.selected_id` changes. `Ui.virtual_list_with(items, key_fn, ctx_fn, row_fn)` computes a tiny value-semantic `RowCtx` (e.g., `{ is_selected: Bool, is_hovered: Bool }`) and applies structural `Eq` (`ADR-094`) **before** invoking `row_fn`:
   - Only the previously selected row (`true -> false`) and newly selected row (`false -> true`) fail early cutoff.
   - Re-evaluation cost drops from $O(K)$ to **$O(\text{changed\_rows})$** (typically $2$ rows instead of $60$).
3. **Hash-Indexed LIS Keyed Diffing (L3 Reconciliation):** For the visible key window $K$, L3 compares old visible keys against new visible keys using a hash-indexed **Longest Increasing Subsequence (LIS)** pass, emitting minimal atomic `PatchOp` commands (`Insert`, `Remove`, `Move`, `UpdateProp`, `UpdateText`):
   - Worst-case diff complexity: **$O(K \log K)$**; common-case append/scroll/in-place edit: **$O(K)$** with zero DOM/widget thrashing.

### 1.3 MVS-2A Fluent Layout Styling & Pure-Value Event Callbacks

Gift v1.5/v2.0 requires **zero JSX**, **zero HTML template DSLs**, and **zero Lisp-style deeply nested parentheses**. All layout and styling use Gift's frozen 8-construct grammar + L2 `std.ui`:

1. **Flat Specialized Constructors + Fluent `take self -> Self` Modifiers:**
   - Constructors: `Ui.vstack`, `Ui.hstack`, `Ui.zstack`, `Ui.grid`, `Ui.card`, `Ui.text`, `Ui.input`, `Ui.button`, `Ui.virtual_list`, `Ui.virtual_list_with`.
   - Fluent chains (e.g., `Ui.card(children).pad(16).gap(8).grow(1).bg(Theme.surface)`) use value-semantic `self -> Self` signatures.
   - **Pass 4.3 Last-Use Move In-Place Lowering:** Because intermediate builder values have a single linear use, `L1-MemIR` Pass 4.3 automatically lowers fluent modifier chains into **in-place mutation** of `node.style` (`style_flags: u32` bitmask + compact `Style` / `CowArc<Style>`), with **zero `Vec<UiNode>` cloning** and **zero temporary heap allocations**.
2. **3-Tier Conditional Styling Matrix:**
   | Tier | Use Case | Surface Pattern | Lowering & Cost |
   | :---: | :--- | :--- | :--- |
   | **1** | Single property toggle | `.bg(if active { Theme.accent } else { Theme.surface })` | Branchless select into `Style` slot; $O(1)$, 0 allocs. |
   | **2** | Multi-property reusable/conditional bundle | `.apply(if active { active_style } else { Style.empty() })` or `.when(active, fn(n) => n.bg(...).border(...))` | `style_flags == 0` short-circuits to $O(1)$ no-op; `.when` monomorphizes as `NonEsc` sync HOF. |
   | **3** | Multi-branch stateful styling | Native expression block `do { var n = ...; match status { ... }; n }` | In-place MVS-2A `var` mutation on stack; zero extra AST nodes. |
3. **Pure-Value Event Callbacks (Zero `&mut` Captures):**
   - Event handlers (`on_click`, `on_input`, `on_submit`) accept **pure data constructors** (`Msg::SelectRow(row.id)` or `fn(Untrusted<Str>) -> UiMsg`), never mutable closures.
   - L3 lowers `on_click(Msg::...)` to compact `(handler_tag: u32, payload_bytes)` descriptors attached to the retained widget slot.
   - Zone-C `UiMsg` updates Tier 2 local `design` synchronously in the same frame; Zone-A/B `Proposal` enqueues to L4 $\to$ Zone A `on ... when ...`.

### 1.4 Cryptographic Causal-Order Verification (Preventing Stale UI Double-Submit Bugs)

Classic UI frameworks allow a user (or impatient double-click / multi-tab session / delayed mobile tap) to submit a mutation derived from a stale view, triggering double-charges, race-condition overwrites, or out-of-order state corruption. Pass 5 eliminates this class of bug by **cryptographically binding every rendered UI affordance to its exact causal state lineage**.

#### The `CausalProposalToken` Envelope
Whenever Pass 5 materializes a `Proposal`-emitting affordance (e.g., a "Pay $42.00" or "Approve Transfer" button) from Tier 3 `view[DomainState]`, L3 stamps the interactive slot with a signed causal token:

```text
CausalProposalToken {
    proposal_id:        UuidV7,      // Unique monotonic client-generated action ID
    design_id:          GlobalDefId, // Target Zone A `design` identifier
    entity_key:         Bytes32,     // Canonical primary key / aggregate ID
    base_state_seq:     u64,         // Exact Tier-3 `state_seq` from which UI was rendered
    base_state_hash:    Bytes32,     // BLAKE3 hash of the projected Tier-3 state snapshot
    causal_parent_hash: Bytes32,     // BLAKE3(prev_proposal_id || base_state_hash || schema_fp)
    schema_fp:          u64,         // Frozen `GFI1 v2` 64-bit schema fingerprint
    hlc_timestamp:      Hlc64,       // Client Hybrid Logical Clock timestamp
    submit_policy:      SubmitPolicy,// ExactOnceAtSeq | Rebasable | IdempotentIntent
    client_mac:         Bytes32,     // Domain-separated BLAKE3-keyed MAC (or Ed25519 sig) bound to session key
}
```

#### 4-Stage Stale-UI & Double-Submit Rejection Gate
1. **Stage 1 — L4 Instant Latch (0ms, Client-Side):** Clicking an `ExactOnceAtSeq` affordance immediately transitions its `(WidgetPath, RowKey)` slot to `InFlight(proposal_id)` in Tier 1 L4 state. A second physical click 50ms later on the same `(base_state_seq, affordance)` is dropped deterministically at L4 before even reaching the queue.
2. **Stage 2 — Local Causal Continuity Check (0ms, Client-Side):** Before dispatching a `Proposal` to Zone A, L4 verifies `token.base_state_seq == current_view.state_seq` (for `ExactOnceAtSeq`) and `token.causal_parent_hash` matches the active causal tip. If a background push already advanced `state_seq` (e.g., price changed from `$42.00` to `$45.00` while the user's finger was moving), the click is **rejected locally** with `ProposalAck::Rejected { reason: StaleViewCausalMismatch { rendered_seq, current_seq }, policy: Revert }` — the user never accidentally approves a stale price.
3. **Stage 3 — Server-Side Causal & Idempotency Verification (Authoritative):** On the server, Zone A verifies:
   - `client_mac` binds the token to the authenticated `ClientSessionAttestation` (preventing cross-session token replay).
   - `proposal_id` deduplication table (`<tenant_id>:<design_id>:<proposal_id>`) guarantees **at-most-once execution** across network retries, directly feeding Zone A's `IdempotentE2` key (`<workflow_id>:<epoch>:<step_seq>`).
   - For `ExactOnceAtSeq`, server checks `token.base_state_seq == authoritative_state_seq` inside the same ACID `Db.tx` as the `design` transition (optimistic CAS via `Design<*>` / `core_m0`).
4. **Stage 4 — Multi-Tab Causal Serialization:** Across multiple browser tabs sharing the same origin, `LocalOpLog` coordinates via a single BroadcastChannel / SharedWorker / OPFS lease (`OneShotLease` analogue at L4), ensuring two tabs cannot concurrently emit conflicting `ExactOnceAtSeq` proposals from the same `base_state_seq`.

### 1.5 Split-Brain Reconciliation (`ProposalAck` + Key-Anchored `ScrollAnchor`)

When Tier 1 (ephemeral L4 input/scroll), Tier 2 (Zone C view), and Tier 3 (Zone A domain) diverge temporarily during async round-trips or rejections, Pass 5 enforces three second-order locks:
1. **Key-Bound Ephemeral Slots:** L4 indexes focus, caret, selection, IME composition buffer, and in-progress text drafts strictly by **`(WidgetPath, RowKey)`**, never by array position. When `PatchOp::Remove(key)` arrives, L4 atomically drops Tier 1 ephemeral state and blurs focus.
2. **IME-Safe `ProposalAck` Draft Reconciliation:** Every submitted `Proposal` yields either `ProposalAck::Accepted(new_seq)` or `ProposalAck::Rejected { reason, policy: KeepDraft | Revert }`. Each controlled input widget tracks `domain_rev: u64`:
   - **`KeepDraft`:** L4 preserves the user's Tier 1 `draft` and `caret` untouched and surfaces Zone C's `reason` validation badge (never clobbered by `CowArc` early cutoff).
   - **`Revert`** (or **`Accepted`** when `ime_composing == false`): L4 overwrites Tier 1 `draft` from the authoritative Tier 3 `view` and clamps `caret = min(caret, utf8_grapheme_len(draft))`. If `ime_composing == true`, L4 defers the overwrite until `compositionend` so CJK/dead-key input is never corrupted mid-character.
3. **Key-Anchored Scroll Compensation:** L4 passively tracks `(anchor_key: RowKey, anchor_offset_px: f32)` with zero Pass-5 DAG nodes. Whenever `PatchOp::Insert`, `Remove`, or `Move` mutates rows above `anchor_key`, L4 adjusts `scroll_offset` by the exact cumulative layout height delta $\Delta h$ in the **same atomic frame before paint** (falling back to the nearest surviving neighbor key if `anchor_key` was removed), guaranteeing zero viewport jump.

---

## 2. Pillar 2: Local-First Offline Sync & 3-Tier Desync Reconciliation

### 2.1 Isomorphic Zone A `design` Execution on Client (WasmGC / `wasm32-wasip2` / Mobile) & Server

In Gift v1.5/v2.0, **0ms optimistic UI is not an approximation written in JavaScript** — it is the **exact same compiled Zone A `design` state machine** (`core_m0`) executing deterministically on the client.

```text
                ┌────────────────────────────────────────────────────┐
                │       Single Gift Source (`design`, `type`, `spec`)│
                └──────────────┬──────────────────────┬──────────────┘
                               │                      │
             Server Target     ▼                      ▼ Client / Edge Target
     ┌────────────────────────────────┐    ┌──────────────────────────────────────┐
     │ Native Rust (`core_m0` + L4)   │    │ Dual-Plane Edge Client Runtime       │
     │ • `axum` / `sqlx` / Postgres   │    │ • Plane A (Zone A `core_m0`):        │
     │ • Authoritative `TenantCap<'t>`│    │   `wasm32-wasip2` / Mobile `#![no_std]`│
     │ • Real `E2` Outbox & Fencing   │    │   Deterministic `TotalF64` & `Decimal`│
     │ • Full ACID + RLS Enforcement  │    │ • Plane B (Zone C `std.ui` Pass-5):  │
     └────────────────┬───────────────┘    │   WasmGC structs/arrays (or Native   │
                      │                    │   Taffy+Vello) for 120fps DAG & Diff │
                      │   GFCBOR1 Delta    └──────────────────┬───────────────────┘
                      │   + CausalProposalToken               │
                      └───────────────────◄───────────────────┘
                                  Sync Channel (HTTPS / WebSocket / QUIC)
```

#### Why Dual-Plane WasmGC + `core_m0`?
- **Plane A (Zone A `core_m0` — Linear Memory / `#![no_std]`):** Compiles the exact deterministic `core_m0::step(&State, &Event, &StepCtx, OneShotLease, &mut StepScratch)` with `PTR=4` stack-bound proof (`<= 16 KiB`), canonical `TotalF64`, exact `Decimal<S>` (`I256`), and zero-`alloc` `Bounded*` containers. Because both client and server execute bit-identical IEEE-754 canonicalized `TotalF64`, `Decimal<S>`, and Maranget pattern-matching semantics (`Doc 74`, `Doc 91`), **a valid transition on the client is guaranteed to produce the exact same post-state hash on the server** given the same `base_state_seq` and `StepCtx`!
- **Plane B (Zone C `std.ui` — WasmGC / Native):** Leverages **WasmGC** (`struct.new`, `array.new`, `ref.cast` with zero JS-to-Wasm linear-memory serialization tax) in browsers for Pass-5 DAG nodes, `UiNode` trees, `Style` bitmasks, and DOM interop. On iOS/Android/Desktop, Plane B compiles natively to Swift/Kotlin host bridges or direct `wgpu` + Taffy + Vello rendering.
- **Deterministic Offline `StepCtx`:** While offline, `StepCtx` supplies the client's monotonic HLC (`hlc_now`) and a deterministic `OfflineLease`. Any transition requiring an `E2` external effect or `SealMode::Quorum` barrier is **statically identified** by its effect row: the client runs the local state projection and enqueues a `DeferredE2Intent` without ever attempting to execute the irreversible external side effect locally.

### 2.2 The Local-First Speculative Journal (`LocalOpLog`)

Client persistence (OPFS / IndexedDB in browsers; SQLite WAL in mobile/desktop) stores two cleanly separated snapshots plus an append-only operational log:
1. **`AuthoritativeSnapshot`:** Last server-confirmed Tier 3 state `(server_seq, server_state_hash, schema_fp, state_bytes)`. Never mutated by speculative offline edits.
2. **`LocalOpLog`:** Ordered queue of unacknowledged `SpeculativeEntry` records:
   ```text
   SpeculativeEntry {
       local_seq:            u64,                  // Monotonic client log index
       token:                CausalProposalToken,  // Signed causal envelope (§1.4)
       cmd_payload:          Gfcbor1Bytes,         // Canonical integer-keyed command
       calm_class:           CalmClass,            // MonotoneLattice | RebasableDesign | DeferredE2
       optimistic_post_hash: Bytes32,              // Client-computed BLAKE3 post-state hash
       status:               Pending | InFlight | Rebased | NeedsResolution,
   }
   ```
3. **`OptimisticProjection`:** Derived fold `fold(core_m0::step, AuthoritativeSnapshot, LocalOpLog)`. Pass 5 renders directly from `OptimisticProjection` at **0ms latency**, displaying subtle Tier-2 sync indicators (`Synced` / `PendingOffline` / `ConflictNeedsReview`) per entity key.

### 2.3 The 3-Tier Desync Reconciliation Protocol

When an offline client reconnects (after seconds, hours, or days), the client sends its `SyncFrontier { server_seq, merkle_root, schema_fp }` and pending `LocalOpLog` batch to the server. Every pending entry is classified and reconciled through a deterministic **3-Tier Desync Reconciliation Protocol**:

| Reconciliation Tier | Trigger Condition | Mathematical Mechanism | Latency & Conflict Guarantee |
| :---: | :--- | :--- | :--- |
| **Tier 1: Fast-Forward & CALM Lattice Merge** | Server state either did not advance (`head_seq == base_state_seq`), OR server advanced only on **disjoint field projections** or **sealed `std.calm` ACI lattices** (`Max`, `Min`, `SetUnion`, `MapUnion`, `Lww(HLC)`, `RgaText`). | Commutative join $S_{\text{new}} = S_{\text{srv}} \sqcup \Delta_{\text{cli}}$ verified by L1 CALM monotonicity & ACI laws (`Doc 96`). | **Zero conflict, 0 rollbacks.** Server commits in 1 ACID TX and returns `SyncAck::FastForward(new_seq)` with $O(\Delta)$ delta patch. |
| **Tier 2: Deterministic Operational Rebase** | Non-commutative Zone A `design` mutations touch overlapping state (e.g., two offline edits to the same order or budget) with **no** `E2` side effect or `ExactOnceAtSeq` lock violation. | Server (and client preview) rewinds speculative branch to `AuthoritativeSnapshot`, applies authoritative server deltas `[base_seq+1 .. head_seq]`, then **replays `LocalOpLog` entries deterministically through Zone A `core_m0::step` + `spec` invariants**. | **100% invariant-preserving.** Entries whose `when` guards & `must` clauses still hold commit as `ProposalAck::RebasedAccepted(new_seq)`. Entries violating invariants fail cleanly as `ProposalAck::Rejected { reason, policy: KeepDraft \| Revert }`. |
| **Tier 3: Irreversible `E2`, Schema-Cut, or Semantic Conflict** | Offline entry carries `DeferredE2Intent`, `ExactOnceAtSeq` mismatch, `Axiom A2` Tier-III schema cut (`schema_fp` incompatible), revoked `TenantCap`, or domain-level semantic collision (e.g., oversold inventory). | **Fail-closed safety barrier.** Server refuses silent auto-merge and never fires speculative `E2`. Returns structured `ConflictDescriptor { server_state, client_intent, violated_spec_clause, allowed_resolutions }`. | **Zero lost user work, zero duplicate `E2`.** Client preserves user input via `KeepDraft` and renders typed `ConflictCard` (`AcceptServer` / `ReapplyWithNewBaseSeq` / `ManualMerge`). |

#### Formal Rebase Soundness Property (Theorem `T-SYNC-REBASE`)
*For any Zone A `design` $D$ with verified invariants $\Phi_D$, authoritative server history $H_{\text{srv}}$ producing state $S_{\text{srv}} \models \Phi_D$, and offline client log $L_{\text{cli}} = [p_1, \dots, p_m]$:*
1. **Safety Preservation:** After Tier 1/2/3 reconciliation, the resulting authoritative state $S_{\text{final}}$ satisfies $S_{\text{final}} \models \Phi_D$, and no `E2` outbox entry is enqueued unless its preconditions hold against $S_{\text{srv}}$ under an active server-minted `TenantCap<'t>`.
2. **Client-Server Convergence:** Applying the server's `SyncDelta` to the client's `AuthoritativeSnapshot` and pruning acknowledged/resolved entries from `LocalOpLog` yields a client `OptimisticProjection` whose BLAKE3 state hash equals `server_state_hash` bit-for-bit.
3. **Deterministic Bug Reproducibility (`GFTREC01`):** Every client `LocalOpLog` + `SyncFrontier` sequence can be exported as a compact `GFTREC01` flight-recorder bundle (with `Secret<T>` statically scrubbed by `ObsSafe`) and replayed deterministically in Gift's Tier 2 `SimRuntime` DST harness (`gift replay --client-trace`) to reproduce any offline desync bug with 100% fidelity.

---

## 3. Pillar 3: End-to-End Full-Stack Type & Authz Continuity

### 3.1 Zero OpenAPI / GraphQL Codegen Drift via Frozen `GFI1 v2`

In traditional stacks, backend domain models, API schemas (OpenAPI/GraphQL/Protobuf), frontend TypeScript types, and form validators are four separate sources of truth that drift on every sprint. Gift eliminates this entire class of tooling by making the compiler-emitted **`GFI1 v2` binary interface** (`Doc 48`, `Doc 79`) the **sole canonical contract** across backend, edge, and client:

```text
  Backend Gift Package (`type`, `design`, `effect`, `spec`)
                         │
                         ▼ (P1.5 / P7 Compilation — Zero User Code Exec)
           ┌─────────────────────────────┐
           │   Frozen `GFI1 v2` Artifact │
           │  • 208B SHA-256 Header      │
           │  • `0x0001` TYPE_EFFECT     │
           │  • `0x0002` COHERENCE_INDEX │
           │  • `0x0003` STACK_BOUNDS    │
           │  • `0x0004` EXPORTED_SPECS  │
           │  • `0x0005` SCHEMA_WIRE     │
           │    (`schema_fp: u64`, tags) │
           └──────┬──────────────┬───────┘
                  │              │
      Native Gift │              │ Polyglot Edge Clients (`gift bindgen`)
      `std.ui`    ▼              ▼ (TS/Zod, Swift 6, Kotlin, Go)
   Direct `use` import     Deterministic 1:1 Wire Projection
   (Zero codegen step!)    (`X-Gift-Schema-FP` + `@tag(u32)` GFCBOR1)
```

- **Pure Gift Full-Stack (`std.ui` + `std.sync`):** Frontend modules directly `use` the backend's exported `type`, `design`, and `spec` symbols via `GFI1 v2`. There is **literally zero codegen step** — renaming a field or tightening a `spec` constraint immediately produces a compile-time error in the UI view at `P1.2` in `<50ms` via Salsa incremental queries.
- **Polyglot Escape Hatch (`gift bindgen`):** Teams embedding Gift backends into existing React/SwiftUI/Jetpack Compose apps consume the exact same `GFI1 v2` `0x0005 SCHEMA_WIRE_MANIFEST`, generating zero-drift TypeScript/Zod, Swift 6, or Kotlin DTOs where `Decimal<S>` maps to exact decimal strings / CBOR Tag 4, `spec` range/regex bounds map 1:1 to client validators, and every request carries `X-Gift-Schema-FP: <hex64>`.
- **Zero-Downtime Rolling Client/Server Evolution (`Axiom A2`):**
  - **Tier I (Additive Fields / Defaults):** Old N-1 mobile/browser clients continue operating seamlessly against N+1 servers via `0x0005` integer field tags and declaration-order defaults (`Doc 67`).
  - **Tier II/III (Breaking Schema Cut):** Server detects incompatible `X-Gift-Schema-FP` and returns `409 Conflict` + `E-WIRE-SCHEMA-DRIFT` carrying a `MigrationAdvisory` (`UpgradeRequired | MigrateLocalLogViaLens`). The client freezes new `LocalOpLog` submissions, preserves pending drafts safely in OPFS/SQLite, and prompts or hot-reloads the new WasmGC bundle without losing offline edits.

### 3.2 End-to-End `TenantCap<'t>` & Mode-3 IFC Authz Continuity

Sharing types between backend and frontend is dangerous if authorization or confidentiality boundaries blur. Gift enforces **asymmetric authority with symmetric schemas**:

1. **Zero Client-Side Authority Minting (`TenantCap<'t>` Never Leaves the Server):**
   - Rank-2 `'t`-branded `TenantCap<'t>` and `Query<'t, ...>` (`Doc 102`) are strictly **server-only linear/scoped capabilities**. Attempting to serialize `TenantCap<'t>` into a `GFCBOR1` wire frame or pass it into a `std.ui` view is a compile-time error (`E-UI-CAP-ESCAPE` / `E-EFF-TENANT-BRAND-MISMATCH`).
   - Instead, upon login, the server's `Auth.authenticate` issues a short-lived, cryptographically signed **`ClientSessionAttestation`**:
     ```text
     ClientSessionAttestation {
         tenant_id:     TenantId,
         principal_id:  PrincipalId,
         role_mask:     u64,        // Coarse UI affordance capability bitmask
         auth_epoch:    u64,        // Incremented on role revocation / password reset
         issued_at:     UnixSec,
         expires_at:    UnixSec,
         session_sig:   Ed25519Sig, // Verified server-side before minting TenantCap<'t>
     }
     ```
2. **Compile-Time `Secret<T>` Non-Interference at the UI Boundary (`ClientViewSpec`):**
   - When a backend `type` contains `Secret<T>` fields (e.g., `password_hash`, `stripe_secret_key`, `ssn`), the `GFI1 v2` `ClientViewSpec` projection **statically strips all `Secret<T>` fields** from response wire codecs and marks them write-only in request codecs.
   - Any `std.ui` view attempting to bind a `Secret<T>` value to `Ui.text(...)` or log it to `Observe` is rejected at `P2.0` (`E-UI-SECRET-LEAK`), extending `Doc 100` TINI non-interference end-to-end into the browser DOM.
3. **Zero-Drift Affordance Gating + Authoritative Server Re-Verification:**
   - **Client UX (Optimistic Gating):** `std.ui` reads `ClientSessionAttestation.role_mask` to show/hide/disable buttons and runs exported `0x0004 EXPORTED_SPEC_CLAUSES` locally for 0ms inline validation.
   - **Server Enforcement (Authoritative):** Every incoming `Proposal` arrives over the wire typed as **`Untrusted<ProposalWire>`** (Seam S2). The server verifies `ClientSessionAttestation` (checking `auth_epoch` against revocation cache), mints a fresh Rank-2 `'t`-branded `TenantCap<'t>`, executes the Zone A `design` transition and RLS-enforced `Query<'t, ...>` under `'t`, and returns `ProposalAck`. A compromised or modified browser client **can never bypass RLS, forge `TenantCap<'t>`, or violate Zone A `spec` invariants**.

---

## 4. Class B Wire Formats, Compiler Pipeline Placement & Diagnostic Catalog

### 4.1 Compiler Pipeline Placement (Strictly Outside Wall 2 TCB)

Pass 5 and `std.sync` integrate into Gift's acyclic `P0–P8` pipeline with **zero cyclic dependencies** and **zero Wall 2 TCB expansion**:

| Pipeline Stage | Responsibility for Track B10 | Wall 2 TCB Impact |
| :--- | :--- | :---: |
| **`P1.2` / `P2.0`** | Type-check `std.ui` views; enforce Seam S2 (`Untrusted<T>`), Seam S3 (zero `Cap` in UI), `Secret<T>` non-interference (`E-UI-SECRET-LEAK`), and `NonEsc` `row_fn` checks. | `+0 LOC` |
| **`P4.1–P4.6`** | MVS-2A Pass 4.3 lowers fluent `take self -> Self` style chains to in-place `Style` mutation; Pass 4.6 proves `PTR=4` 16 KiB stack bound for client `core_m0`. | `+0 LOC` |
| **`P5.0` (Pass 5)** | **Signed Causal DAG Lowering (Zone C only):** Extracts `PosRead` field-path projections, inserts Salsa red-green `CowArc` cutoff gates, assigns `topo_rank`, emits `PatchOp` LIS differ & `CausalProposalToken` stamps. | `+0 LOC` |
| **`P6.0` Codegen** | Dual-target emission: `core_m0` $\to$ `wasm32-wasip2` / native `#![no_std]`; `std.ui` $\to$ WasmGC / native Taffy+Vello host bindings. | `+0 LOC` |

### 4.2 Track B10 Class B Diagnostic Catalog (`E-UI-*` / `E-SYNC-*` / `W-UI-*`)

All Track B10 diagnostics live strictly in the post-v1.0 Class B namespace (zero collision with frozen Class A v1.0 diagnostics in `Doc 98`):

| Diagnostic Code | Severity | Phase | Trigger Condition & Remediation |
| :--- | :---: | :---: | :--- |
| **`E-UI-CAP-ESCAPE`** | Error | `P1.2` | A `std.ui` view captures or accepts a Zone A/B `Cap` (including `TenantCap<'t>`, `Db`, `E2`). Emit a typed `Proposal` instead (Seam S3). |
| **`E-UI-SECRET-LEAK`** | Error | `P2.0` | A `Secret<T>` value flows into `Ui.Node`, `PatchOp`, or client response projection. Strip via `ClientViewSpec` or use write-only input binding. |
| **`E-UI-UNTRUSTED-DIRECT-COMMIT`** | Error | `P2.0` | Tier 2 `Untrusted<Str>` input passed directly to Zone A `Proposal` without `verify()` / `spec` sanitizer (Seam S2). |
| **`E-UI-UNBOUNDED-LIST-KEY`** | Error | `P5.0` | `Ui.virtual_list` / `Ui.keyed_list` uses an array index instead of a stable `Eq + Hash` `RowKey`, risking Tier 1 caret/focus split-brain. |
| **`E-SYNC-OFFLINE-E2-DIRECT`** | Error | `P2.0` | Client-compiled `design` transition attempts to execute an `E2` effect synchronously offline instead of staging a `DeferredE2Intent`. |
| **`E-SYNC-NON-MONOTONE-TIER1`** | Error | `P5.0` | Entity annotated for Tier 1 auto-merge contains non-ACI fields not covered by `std.calm` sealed lattices; downgrade to Tier 2 Operational Rebase. |
| **`W-UI-COARSE-BROADCAST-READ`** | Warning | `P5.0` | `Ui.virtual_list` `row_fn` reads a broad external scalar directly; quick-fix suggests `Ui.virtual_list_with` `RowCtx` early cutoff. |

---

## 5. Track B10 Architecture Decision Records (Class B ADRs)

- **`ADR-B10-01` (3-Tier Stratified UI State over Signals/VDOM):** Partition UI state strictly into L4 Ephemeral (Tier 1), Zone-C Local View `design` (Tier 2), and Zone-A/B immutable `view[DomainState]` (Tier 3). Eliminates `useState`/`Signal` memory leaks, IME/caret corruption, and $O(N)$ re-renders with `+0` keywords.
- **`ADR-B10-02` (Pass-5 `PosRead` Field-Granular DAG + `O(viewport)` Sync Windowing):** Record static field-path projections (`PosRead(S::f)`) with Salsa red-green `CowArc` cutoffs, synchronous `NonEsc` `Ui.virtual_list_with` windowing, and hash-indexed LIS diffing ($O(K \log K)$).
- **`ADR-B10-03` (Signed `CausalProposalToken` & 4-Stage Double-Submit Gate):** Cryptographically bind every `Proposal`-emitting widget to `(proposal_id, base_state_seq, base_state_hash, causal_parent_hash, schema_fp)` to eliminate stale-UI double-submit and TOCTOU races across tabs and flaky mobile networks.
- **`ADR-B10-04` (Dual-Plane Edge Runtime — Deterministic `core_m0` + WasmGC `std.ui`):** Run bit-identical Zone A `core_m0` (`wasm32-wasip2` / `#![no_std]`) alongside WasmGC (browser) or Taffy+Vello (native) for Zone C `std.ui`, yielding 0ms optimistic UI with zero duplicated business logic.
- **`ADR-B10-05` (3-Tier Desync Reconciliation Protocol):** Reconcile offline `LocalOpLog` edits strictly via Tier 1 (CALM ACI lattice fast-forward), Tier 2 (deterministic Zone A `design` replay preserving all `spec` invariants), and Tier 3 (fail-closed `DeferredE2Intent` / `ConflictCard` human-in-the-loop resolution).
- **`ADR-B10-06` (`GFI1 v2` Full-Stack SSOT & Asymmetric `ClientSessionAttestation` $\leftrightarrow$ `TenantCap<'t>` Bridge):** Drive all frontend types, `spec` validators, and `GFCBOR1` wire codecs directly from frozen `GFI1 v2` (`0x0001`–`0x0005`) while keeping `TenantCap<'t>` strictly server-side and enforcing `Secret<T>` non-interference across the DOM boundary.

---

## 6. 25-Point Supreme Audit Constitution Compliance Verification

| Constitutional Law(s) | Track B10 Verification Evidence | Status |
| :--- | :--- | :---: |
| **Laws 1–4 (Zero Bloat, 8 Constructs, 30 Keywords, `0` `@`)** | All UI (`std.ui`) and sync (`std.sync`) APIs use frozen L0 constructs and fluent MVS-2A value semantics; zero JSX, zero new keywords, zero `@`. | **PASS** |
| **Laws 5–7 (3-Zone Control, Seams S1–S5, Hygiene)** | UI lives in Zone C (zero `Cap`, Seam S3), receives immutable `view` (Seam S4), ingests `Untrusted<T>` (Seam S2), and submits typed `Proposal`s to Zone A. | **PASS** |
| **Laws 8–11 (MVS-2A, Determinism, `TotalF64`/`Decimal`, Zero UB)** | Fluent styling lowers in-place via Pass 4.3; client/server `core_m0` share bit-identical `TotalF64`/`Decimal<S>` and `PTR=4` stack bounds. | **PASS** |
| **Law 12 (Dual-Wall & `{syn, sha2}` Wall 2 TCB Hygiene)** | Pass 5, WasmGC lowering, `LocalOpLog`, and `std.ui` live strictly outside Wall 2 (`+0 LOC` TCB). SHA-256 reserved for `GFI1 v2`; BLAKE3 for causal/DAG digests. | **PASS** |
| **Laws 13–17 (IFC, `Secret<T>`, `TenantCap<'t>`, RLS)** | `ClientViewSpec` strips `Secret<T>` (`E-UI-SECRET-LEAK`); `TenantCap<'t>` never leaves server (`E-UI-CAP-ESCAPE`); server re-verifies every `Untrusted<ProposalWire>`. | **PASS** |
| **Laws 18–21 (`E2` Safety, CALM, Axiom A2 Evolution)** | Offline `E2` strictly deferred (`DeferredE2Intent`); Tier 1 uses sealed `std.calm` lattices; `X-Gift-Schema-FP` enforces zero-downtime `GFI1 v2` client/server evolution. | **PASS** |
| **Laws 22–25 (Zero-RCE, `GFTREC01` Replay, Honest Boundaries)** | `GFI1 v2` inspection executes zero user code; client `LocalOpLog` exports `ObsSafe` `GFTREC01` traces for Tier 2 DST replay; Tier 3 conflicts fail closed honestly. | **PASS** |
