# 62. Engineering Detail: `gift-lsp` Daemon, `GFTSPAN2` Reverse-Symbolication, `GFTREC01` Time-Travel DAP & AI-Native MCP Compiler Protocol

> **Status:** Normative Engineering Specification (Milestone 38 — Pure Design Only, Zero Rust Implementation)  
> **Constitutional Authority:** Audited against the Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`), Milestone 34 Human-AI Synergy (`Doc 22`), Milestone 36 Unified Diagnostic Constitution v2 (`Doc 44`), Milestone 37 Incremental Salsa 2022 / `GFI1 v2` (`Doc 48`), and Milestone 37 Runtime / `GFTREC01` (`Doc 51`).  
> **Scope:** Complete developer-tooling, IDE language server (`gift-lsp`), reverse-symbolication (`GFTSPAN2`), time-travel debugger (`gift debug` / DAP over `GFTREC01`), and AI-native compiler server (`gift lsp --mcp`) engineering protocols.  
> **Budget Impact:** **`+0` global keywords** (frozen at 30) · **`+0` `@` tokens** · **`+0` top-level constructs** (frozen at 7) · **`+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB** · **Zero `.rs` implementation**.

---

## 0. Architectural Unification & Constitutional Invariants

Modern language toolchains fragment developer experience across four disconnected processes that re-parse code differently, disagree on diagnostics, leak compiled internals into stack traces, and starve AI coding agents with unstructured text dumps. Gift v1.0 unifies the **IDE Language Server (`gift-lsp`)**, **Reverse-Symbolication Engine (`GFTSPAN2`)**, **Time-Travel Debugger (`gift debug` DAP over `GFTREC01`)**, and **AI Compiler Server (`gift lsp --mcp`)** around **four shared, cryptographically pinned single sources of truth**:

```text
  ┌───────────────────────────────────────────────────────────────────────────────────┐
  │                      UNIFIED GIFT v1.0 DEVELOPER & AI PLANE                       │
  ├─────────────────────────┬────────────────────────────┬────────────────────────────┤
  │  IDE Client (VS Code /  │  Time-Travel Debugger      │  AI Agent / Co-Author      │
  │  Neovim / Zed / Helix)  │  (DAP Client + Timeline)   │  (MCP 2025-03-26 Client)   │
  └────────────┬────────────┴─────────────┬──────────────┴─────────────┬──────────────┘
               │ LSP 3.17 (JSON-RPC 2.0)  │ DAP + Gift Time-Travel     │ MCP (JSON-RPC 2.0)
               ▼                          ▼                            ▼
  ┌──────────────────────────────────────────┐   ┌────────────────────────────────────┐
  │         `gift-lsp` Unified Daemon        │   │        `gift debug` DAP Proxy      │
  │  ┌────────────────────────────────────┐  │   │  ┌──────────────────────────────┐  │
  │  │ Main RPC Loop + VFS (`Rope`)       │  │   │  │ Mode A: Live (`lldb-dap`/gdb)│  │
  │  │ + `ModuleSlot` + `EditGen(u64)`    │  │   │  │ Mode B: Time-Travel Replay   │  │
  │  ├─────────────────┬──────────────────┤  │   │  │   (`SimRuntime` + `GFTREC01`)│  │
  │  │ Salsa 2022 Pool │ Shadow Overlay   │  │   │  └──────────────┬───────────────┘  │
  │  │ (Snapshots,     │ (`gift_verify_   │  │   │                 │                  │
  │  │  <50ms p99)     │  patch` sandbox) │  │   │                 ▼                  │
  │  └────────┬────────┴────────┬─────────┘  │   │    `GFTSPAN2` Reverse-Symbolizer   │
  │           │                 │            │   │    + Strict `<REDACTED:Secret>`    │
  │           ▼ (Out-of-Salsa)  ▼            │   │      Airlock                       │
  │  `SmtWorkerPool` (`cvc5`/Z3 + `MARCO`)   │   └────────────────────────────────────┘
  │  + `GFTPC001` BLAKE3 Proof Cache         │
  └──────────────────────────────────────────┘
```

### Five Inviolable Engineering Laws

| Law | Name | Normative Guarantee |
| :---: | :--- | :--- |
| **L-DX-1** | **Sub-50ms Keystroke Law** | Every incremental edit in a 1,000,000-LOC monorepo completes VFS patch $\to$ `parse_file` $\to$ `module_api_skeleton` $\to$ `check_item_body` $\to$ `tier1_verify_item` $\to$ diagnostic/inlay emission in **`< 50 ms` p99** via Salsa 2022 `ModuleSlot` isolation and 4-hash early cutoff. |
| **L-DX-2** | **Zero-Blocking SMT Law** | External SMT solvers (`cvc5`, Z3) and `MARCO` MUS extractors **never** execute inside Salsa queries. They run strictly in an out-of-Salsa `SmtWorkerPool` with OS process-group preemption and `vc_hash`-keyed merge. |
| **L-DX-3** | **Zero-Leakage Symbolication Law** | Generated Rust internals (`_sN`, `__bb`, `core_m0`, `.rs` file paths, `PersistedCps` state enums) **never** surface in LSP diagnostics, DAP stack frames, or MCP responses. Every runtime `SpanId(u32)` reverse-maps cleanly via `GFTSPAN2`. |
| **L-DX-4** | **Absolute Secret/PII Redaction Law** | Any value whose static type satisfies `contains_secret(T)` (`Secret<T>`) or `contains_sealed_pii(T)` (`SealedPii<T>`) is rendered **strictly as `<REDACTED:Secret>`** across DAP `variables`, `evaluate`, `setExpression`, memory inspection, `GFTREC01` replay, and MCP responses. |
| **L-DX-5** | **Anti-Spec-Weakening Law (`spec_immutable: true`)** | `gift lsp --mcp` enforces `spec_immutable: true` at the AST and `spec_hash` boundary inside an ephemeral Shadow Salsa Overlay. Any AI patch attempting to delete, weaken, or modify a `spec` clause, `states {}` invariant, or `EffectBudget` is **hard-rejected before typechecking**. |

---

## 1. `gift-lsp` Architecture (Salsa 2022 Snapshot Isolation & `<50ms` Latency)

### 1.1 Exact Thread & Process Architecture

`gift-lsp` is a single multi-threaded OS process (plus bounded OS-isolated child solver process groups for Tier 2/3 SMT) partitioned into **four strictly decoupled execution planes** communicating exclusively via bounded lock-free channels:

```text
  stdin/stdout (or TCP) ──► [Thread 1: IO Reader] ──► (bounded mpsc: 1024)
                                                             │
                                                             ▼
                                                [Thread 2: Main RPC & VFS Loop]
                                                - Owns mutable `GiftDb` root handle
                                                - Owns VFS `Rope` buffers + `PositionEncoding`
                                                - Owns monotonic `EditGen(u64)`
                                                - Mutates `SourceFile` / `ModuleSlot` (eq-guarded)
                                                - Triggers `salsa::Cancelled` on mutation
                                                - Dispatches `GiftDb::snapshot()` to Worker Pool
                                                - Stages 2-Epoch Zero-Flicker Diagnostics
                                                - Serializes responses ──► [Thread 3: IO Writer]
                                                       │                        ▲
                        ┌──────────────────────────────┴──────────────┐         │
                        ▼ (Priority Queue: P0..P3)                    ▼         │
  ┌────────────────────────────────────────────┐   ┌────────────────────────────┴─────────────┐
  │ [Pool A: Cancellable Salsa 2022 Workers]   │   │ [Pool B: Out-of-Salsa `SmtWorkerPool`]   │
  │ Size: min(8, max(2, cpus - 2))             │   │ Size: Semaphore(min(smt_max_workers,     │
  │ - Holds immutable `GiftDb::snapshot()`     │   │                 max(1, cpus / 2)))       │
  │ - Runs P0–P4 + Tier 1 (`<5ms`) queries     │   │ - 250ms per-file debounce timer          │
  │ - Catches `salsa::Cancelled` cleanly       │   │ - `vc_hash = BLAKE3(vc_smt2)` dedup      │
  │ - Emits Tier 2 VC jobs to `SmtWorkerPool`  │   │ - `GFTPC001` persistent proof cache      │
  │ - Zero blocking syscalls / zero SMT spawns │   │ - Spawns `cvc5`/Z3 in isolated PGID /    │
  └────────────────────────────────────────────┘   │   Win32 Job Object (`-T:5`, 512 MiB cap) │
                                                   │ - Preemptive `killpg` on stale `EditGen` │
                                                   └──────────────────────────────────────────┘
```

#### Plane-by-Plane Concurrency & Isolation Contracts

1. **Plane 1 — IO Reader & IO Writer Threads (`2` dedicated OS threads):**
   - Strictly decouple JSON-RPC 2.0 `Content-Length` framing from compiler computation so large diagnostic bursts or slow editor clients never stall Salsa mutation or cancellation signals.
   - Support both LSP 3.17 (`gift lsp`) and MCP 2025-03-26 (`gift lsp --mcp`) framing on independent transport channels sharing the same `GiftDb` core.
2. **Plane 2 — Main RPC & VFS Loop (`1` single-threaded event loop):**
   - **Exclusive Mutator Invariant:** This thread is the **sole owner** of `&mut GiftDb`. No worker thread ever mutates Salsa inputs.
   - **VFS Rope & Encoding Safety:** Negotiates `PositionEncodingKind::UTF8` during `initialize` (falling back to `UTF16` for legacy editors). Maintains a `ropey::Rope` per open document so incremental `textDocument/didChange` edits apply in $O(\log N)$ time with surrogate-safe UTF-16 clamping via tracked `line_index(db, file)`.
   - **Equality-Guarded `ModuleSlot` Mutations:** On `didChange`, `didOpen`, `didClose`, `didCreateFiles`, `didDeleteFiles`, or `didRenameFiles`:
     1. Compute updated `Arc<str>` from the `Rope`.
     2. Compare against current `SourceFile.text(db)`; if byte-identical, return immediately (0 Salsa revision increment).
     3. Increment monotonic `EditGen(u64)` and write to `SourceFile` or the 1–2 affected `ModuleSlot`s (Doc 48 §2.1).
     4. Salsa's internal revision bump automatically raises `salsa::Cancelled` on any in-flight Plane 3 worker holding an older snapshot.
   - **Durability Tiers:** `Durability::HIGH` (`StdVfs`, `ExternalGfi1`), `Durability::MEDIUM` (`PackageManifest`, `EffectBudgetInput`, `LockfileV2`), `Durability::LOW` (`SourceFile`, `ModuleSlot`).
   - **Idle Memory Hygiene:** After `idle_evict_ms` (`30_000 ms`) of zero edits, invokes `db.trigger_lru_eviction()` to enforce `salsa_heavy_lru = 128`, `salsa_line_index_lru = 256`, and `salsa_interned_gc_revisions = 3`, keeping steady-state RSS under `350 MiB` on a 1M-LOC monorepo while retaining the unbounded 4-hash early-cutoff firewall (`< 2.5 MiB` for 4,000 modules).
3. **Plane 3 — Cancellable Salsa 2022 Worker Pool (`Pool A`):**
   - Each job receives a cheap `GiftDb::snapshot()` (`Arc`-cloned revision handle) and a `Priority` class:
     - **`P0 (Interactive Cursor)`**: `textDocument/completion`, `textDocument/hover`, `textDocument/definition`, `textDocument/signatureHelp`.
     - **`P1 (Visible Viewport)`**: `textDocument/inlayHint`, `textDocument/semanticTokens/full/delta`, `textDocument/diagnostic` (active tab), `textDocument/codeAction`.
     - **`P2 (Background Open Tabs & MCP)`**: `gift_check_json`, `gift_gfi_slice`, `gift_decide_inspect`, `textDocument/codeLens`, `workspace/symbol`.
     - **`P3 (Warmup / Indexing)`**: Background `module_api_skeleton` pre-warming for cold workspace packages.
   - **Strict Cancellation Discipline:** Every Salsa query checkpoint checks for cancellation. If `salsa::Cancelled` unwinds:
     - For `P0`/`P1` LSP requests, the main loop returns JSON-RPC error `-32801` (`ContentModified`) or `-32800` (`RequestCancelled`), allowing the IDE to immediately reissue against the new `EditGen`.
     - For `P1` push diagnostics, the stale task is silently dropped with zero client emission.
4. **Plane 4 — Out-of-Salsa `SmtWorkerPool` (`Pool B`):**
   - **Never Called From Inside Salsa:** When `tier1_verify_item(db, item)` finishes in `< 5 ms` and encounters a `spec` obligation not discharged by the in-process Tier 1 solver (e.g., non-linear arithmetic, quantified collection invariants, `conserves` over complex branches), it returns `Tier1Verdict::NeedsTier2 { vc_hash, vc_smt2, item_id, span_id, obligation_kind }`.
   - **Dispatch Pipeline:**
     1. **250ms Per-File Debounce:** Coalesces rapid typing bursts so solvers are never spawned mid-identifier.
     2. **`GFTPC001` Proof Cache Lookup:** Checks persistent on-disk + in-memory LRU proof cache keyed by `vc_hash = BLAKE3("GIFT:SMT:VC:V2\0" || vc_smt2)`. Cache hits resolve in `< 0.5 ms` with zero solver spawn.
     3. **In-Flight Deduplication:** A `DashMap<VcHash, SmallVec<[JobWaiter; 4]>>` ensures identical VCs across edits or tabs never run twice.
     4. **Bounded Concurrency & Hard Resource Caps:** Acquires a permit from `Semaphore(min(smt_max_workers, max(1, cpus / 2)))` (default `smt_max_workers = 2`). Spawns `cvc5` (primary, Alethe proof output) or Z3 (secondary/CEGIS) with hard timeout `-T:5` (`5_000 ms`, configurable via `[limits.lsp].smt_timeout_ms`) and memory cap `memory_max_size=512` (`512 MiB`).
     5. **OS Process-Group Preemption (Zero Zombie Solvers):**
        - **Linux/macOS:** Child spawns with `setpgid(0, 0)` + `PR_SET_PDEATHSIG(SIGKILL)` (Linux). On cancellation (`EditGen` superseded or `vc_hash` no longer live in any open tab), the supervisor sends `killpg(pgid, SIGKILL)` and reaps via `waitpid(-pgid)` before releasing the semaphore permit.
        - **Windows:** Child is assigned to a `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` Win32 Job Object; closing the handle atomically terminates the entire solver tree.
     6. **Verification Merge:** Completed `SmtOutcome` (`Proved(alethe_hash) | Counterexample(marco_mus) | Timeout | Unknown`) is posted back to Plane 2 tagged with `vc_hash`, merged strictly into the presentation overlay (never into `GiftDb`), and refreshes diagnostics/hover/inlay hints for every open file still referencing that exact `vc_hash`.

---

### 1.2 Sub-50ms Latency Budget Breakdown (1,000,000-LOC Monorepo)

Target: **p99 `< 50 ms`** from `textDocument/didChange` receipt to updated diagnostics + inlay hints + semantic tokens on a 4,000-file, 1M-LOC Gift monorepo.

| Stage | Subsystem / Salsa Query | Typical (p50) | Tail Budget (p99) | Why It Stays Bounded at 1M LOC |
| :---: | :--- | :---: | :---: | :--- |
| 1 | JSON-RPC decode + `ropey::Rope` incremental patch | `0.2 ms` | `0.8 ms` | $O(\log N)$ rope edit; zero full-file allocation until `Arc<str>` materialization |
| 2 | `ModuleSlot` / `SourceFile` eq-guarded write + cancel | `0.1 ms` | `0.5 ms` | Mutates exactly 1 `SourceFile`; 0 cascade to other 3,999 `ModuleSlot`s |
| 3 | `line_index(file)` + `parse_file(file)` (`P0.0`–`P0.5`) | `1.2 ms` | `4.5 ms` | Single-file LL(2) + Pratt parser; 0 backtracking; bounded `MAX_PARSE_DEPTH = 256` |
| 4 | `module_api_skeleton(slot)` (`P1.0` Firewall #1) | `0.3 ms` | `1.2 ms` | Span-erased `api_hash` BLAKE3 check; body edits cut off here (**0** downstream pkg re-resolutions) |
| 5 | `resolve_module_names(slot)` (local file only) | `0.8 ms` | `3.0 ms` | Reads cached `package_name_map` (early-cutoff green) |
| 6 | `check_item_body(edited_item)` (`P1.5`–`P3.0`) | `3.5 ms` | `14.0 ms` | **Per-item granularity**: only the edited `fn`/`on` item re-checks; sibling items in the same file stay cached |
| 7 | `memir_item(edited_item)` (`P4`) | `1.5 ms` | `6.0 ms` | Single-item MVS-2A borrow/alias + `StaleView` + stack-bound analysis |
| 8 | `tier1_verify_item(edited_item)` (`P6` Tier 1) | `2.0 ms` | `8.0 ms` | In-process `<5ms` affine/IDL/EUF/ADT solver; heavy VCs offloaded to `SmtWorkerPool` |
| 9 | Inlay Hints + Semantic Token Delta + Zero-Flicker Diag Diff | `1.0 ms` | `5.0 ms` | Viewport-scoped inlay hints + `resultId` delta tokens + `vc_hash` carry-over |
| 10 | JSON-RPC encode + IO Writer flush | `0.4 ms` | `1.5 ms` | Pre-sized buffer on dedicated writer thread |
| **Total** | **End-to-End Keystroke-to-IDE-Feedback** | **`11.0 ms`** | **`44.5 ms`** | **Strictly `< 50 ms` p99** (`5.5 ms` headroom) |

---

### 1.3 Exact Inlay Hints Specification (`textDocument/inlayHint`)

`gift-lsp` computes viewport-scoped inlay hints (`params.range`) directly from `TypedBody`, `MemIrBody`, `Tier1Verdict`, and the `SmtWorkerPool` overlay. Every hint category is individually toggleable in client settings (`gift.inlayHints.*`), with zero noise on already-explicit annotations.

| Hint Category | Trigger Site in `.gift` Source | Rendered Hint Format (Return-First M36) | LSP `kind` & Interactivity |
| :--- | :--- | :--- | :--- |
| **1. Inferred Private-Helper `! E` & `with Eff`** | Any non-exported (`private`) `fn` whose signature omits explicit `! E` or `with Eff` (recall: `export` fns require explicit signatures per `E-TYP-EXPORT-SIG-REQUIRED`) | Appended immediately after return type `-> T`: e.g., **`! DbErr \| ValidationErr with Db.Tx, Clock`** (canonical ACI-sorted `! E` + sorted Remy `with Eff`) | `kind: 1 (Type)`. `textEdits` attached: **double-click / quick-fix materializes** the exact canonical signature into source. |
| **2. Inferred Local Variable Types** | `let x = expr` or `var x = expr` where `expr` is not an obvious literal or constructor (`Order.new(...)`) | `: Order<Paid>` or `: Money<Usd>` after binding identifier | `kind: 1 (Type)`. `label` parts carry `location` pointing to type's `GlobalDefId` for Ctrl-Click navigation. |
| **3. Flow-SMT Proven Bounds & Dimensions** | Arithmetic expressions (`+`, `-`, `*`, `/`), array/slice indices (`xs[i]`), `Money<C>`/`Decimal<S>`, and guarded variables where `P1.0`/`P6` Flow-SMT discharged overflow or range bounds | Inline superscript-style annotation: **`[0..=100]`**, **`len == n`**, **`proven: no overflow`**, **`dim: USD/s`** | `kind: 1 (Type)`. Hover `tooltip` displays the exact dominating path facts $\Phi$ and solver tier (`Tier 1 (0.4ms)` or `Tier 2 (GFTPC001 cached)`). |
| **4. `StaleView` Decay & Re-Entry Markers** | (a) Every `PersistedCps` yield expression where an in-scope persistent `D<S>` binding automatically decays to `StaleView<D<S>>` (`TS-CPS-1`); (b) every `reenter<S>(stale)` call restoring fresh authority | (a) **`⤓ order: StaleView<Order<Paid>>`** at end of yield line; (b) **`⤒ order: Order<Paid> (verified v+1)`** at `reenter` | `kind: 2 (Parameter)` (with custom `data.giftKind = "staleViewDecay"`). Tooltip links to the exact yield point and `E-STATE-STALE-ACROSS-YIELD` docs. |
| **5. MVS-2A `var` / `CowArc` & Verification Tier Badges** | (a) Implicit `CowArc` clone fallback (`W-MEM-COW-QUADRATIC` precursor); (b) `spec` clause verification status | (a) **`cow: clone` / `in-place`**; (b) **`✓ Proven (Tier 1)`**, **`✓ Proven (Tier 2)`**, **`⏳ Verifying…`**, **`✗ Counterexample`** | `kind: 1 (Type)`. Clicking `✗ Counterexample` triggers `gift.showCounterexample` displaying the `MARCO` MUS model. |

#### Representative `textDocument/inlayHint` Wire Payload
```json
{
  "position": { "line": 41, "character": 38 },
  "label": [
    { "value": " ! " },
    {
      "value": "DbErr",
      "location": { "uri": "gift-std:///db.gift", "range": { "start": { "line": 12, "character": 12 }, "end": { "line": 12, "character": 17 } } }
    },
    { "value": " | " },
    {
      "value": "InsufficientFunds",
      "location": { "uri": "file:///repo/src/ledger.gift", "range": { "start": { "line": 8, "character": 12 }, "end": { "line": 8, "character": 29 } } }
    },
    { "value": " with Db.Tx, Observe" }
  ],
  "kind": 1,
  "paddingLeft": true,
  "textEdits": [
    {
      "range": { "start": { "line": 41, "character": 38 }, "end": { "line": 41, "character": 38 } },
      "newText": " ! DbErr | InsufficientFunds with Db.Tx, Observe"
    }
  ],
  "tooltip": {
    "kind": "markdown",
    "value": "Inferred private-helper error union (canonical ACI order) and effect row.\n\n- **Zone:** Zone B (`dist_m2`)\n- **Click to materialize** into explicit signature."
  },
  "data": { "giftKind": "inferredPrivateSig", "editGen": 482 }
}
```

---

### 1.4 Semantic Tokens (`textDocument/semanticTokens`)

`gift-lsp` advertises `full: { delta: true }` and `range: true`. Tokens are emitted in a single $O(N)$ pass over `resolve_module_names` + `check_item_body` + `memir_item`, keyed by monotonic `resultId` so `textDocument/semanticTokens/full/delta` transmits only changed spans (`< 1 KB` per keystroke).

| Legend Index | Semantic Token Type | Gift v1.0 Construct Mapping |
| :---: | :--- | :--- |
| `0..6` | `keyword`, `operator`, `string`, `number`, `comment`, `punctuation`, `namespace` | 30 frozen global keywords, 19-tier Pratt operators, SI/IEC literals, `///`/`//!` docs, module paths |
| `7..10` | `type`, `struct`, `enum`, `enumMember` | `UpperIdent` partition: `type`, `design`, `states {}` variants, `Money<C>`/`Decimal<S>` |
| `11..14` | `function`, `method`, `parameter`, `variable` | `LowerIdent` partition: `fn`, `on` transitions, `let`/`var` locals |
| `15` | `effect` *(custom)* | `effect` declarations, `with Eff` row entries, `handle`/`coherent handle` targets |
| `16` | `typestate` *(custom)* | State parameters in `D<S>`, `from S1 -> S2`, `is .S` narrowing |
| `17` | `specClause` *(custom)* | Contextual `spec` keywords (`when`, `must`, `forbid`, `conserves`, `eventually`, `unique`, `old`, `by`) |
| `18` | `decideHole` *(custom)* | `decide "..."` typed holes (highlighted distinctly until committed) |

**Semantic Token Modifiers (12-Bit Bitmask):**

| Bit | Modifier | Meaning |
| :---: | :--- | :--- |
| `0` | `declaration` | Item or binding declaration site |
| `1` | `readonly` | Immutable `let` binding or pure record field |
| `2` | `modification` | Mutable `var` binding or call-site `var` argument |
| `3` | `zoneA` | Zone A `core_m0` pure/deterministic symbol |
| `4` | `zoneB` | Zone B `dist_m2` effectful/CPS symbol |
| `5` | `zoneC` | Zone C `host_rt` / `extern` boundary symbol |
| `6` | `staleView` | Persistent `D<S>` decayed to `StaleView<D<S>>` after yield |
| `7` | `secret` | `Secret<T>` or `SealedPii<T>` (visual security warning tint) |
| `8` | `untrusted` | `Untrusted<T>` taint-tracked value prior to validation |
| `9` | `ghost` | Proof-only `ghost` variable or `spec` helper |
| `10` | `deprecated` | Symbol annotated with `/// Deprecated` |
| `11` | `defaultLibrary` | Symbol resolved from embedded `gift-std:///...` (`PkgId(0)`) |

---

### 1.5 Go-to-Definition, Hover, CodeLens & CodeActions

- **Go-to-Definition (`textDocument/definition`):** Resolves every identifier, `use` path, `states {}` edge, `coherent handle` dictionary, and `extern` binding to its canonical `GlobalDefId = (PkgId, ModPath, DefId)`:
  - Workspace symbols jump directly to `.gift` file spans via `parse_file(ModuleSlot)`.
  - Embedded standard library symbols (`PkgId(0)`) jump to read-only virtual URI `gift-std:///<module>.gift` served via `gift/virtualDocument` (or `textDocumentContent` LSP 3.18).
  - External dependency symbols jump to the materialized `GFI1 v2` `0x0006 LLM_CONTEXT_STUB` virtual document `gift-gfi:///<pkg>@<ver>/<mod>.gifti`, showing exact types, effects, and `spec` laws with zero missing-source errors.
- **Hover (`textDocument/hover`):** Renders a structured 5-band Markdown card:
  1. Canonical Return-First signature (`fn name<T>(...) -> R ! E with Eff`).
  2. Zone badge (`Zone A: core_m0` / `Zone B: dist_m2` / `Zone C: host_rt`) + `!CPS` / `PersistedCps` / `Rank-2 't` tags.
  3. MVS-2A ownership & layout summary (`Copy` / `CowArc` / `Stack <= N B` / `ObsSafe` / `Secret`).
  4. Merged Tier 1–4 Verification & Evidence Lattice status (`Proven (Tier 1)` / `Proven (Tier 2, GFC1 sha256:...)` / `Dst` / `Trust (expires YYYY-MM-DD)`).
  5. `///` documentation with resolved intra-doc symbol links.
- **CodeActions (`textDocument/codeAction`):** Directly surfaces all `MachineApplicable` `fix_edits` from `gift.diag.v1` (respecting `spec_immutable: true` — never offering a quick-fix that weakens a `spec` block), plus `gift decide inspect` / `gift decide resolve --inline` actions on `decide` holes.

---

### 1.6 Zero-Flicker Incremental Diagnostics Protocol

Traditional LSP servers clear all diagnostics on every keystroke or overwrite slow SMT diagnostics with fast syntax checks, causing severe squiggle flicker. `gift-lsp` eliminates flicker completely via **Two-Epoch Diagnostic Staging + `vc_hash` Carry-Over**:

1. **Dual-Bucket Per-File Diagnostic Store (Owned by Plane 2):**
   ```text
   FileDiagState {
     sync_epoch: EditGen,                      // From Salsa P0..P4 + Tier 1 (<45ms)
     sync_diags: Vec<GiftDiagnostic>,          // Exact current-edit syntax/type/effect/MVS/Tier1
     async_smt_diags: Map<VcHash, SmtDiag>,    // From Out-of-Salsa SmtWorkerPool
     live_vc_hashes: Set<VcHash>,              // VCs still emitted by current sync_epoch
   }
   ```
2. **Zero-Flicker Merge Algorithm on `EditGen = g`:**
   - When Plane 3 finishes `sync_epoch = g` (`< 45 ms`), it yields `(sync_diags, live_vc_hashes)`.
   - **Carry-Over Rule:** Any existing `async_smt_diags[h]` where `h ∈ live_vc_hashes` is **retained immediately** with its span remapped to the new `parse_file` span of `ItemId`/`ClauseId` — **zero flicker** while editing whitespace or unrelated functions in the same file!
   - **Stale Eviction:** Any `async_smt_diags[h]` where `h ∉ live_vc_hashes` is pruned immediately (the edited function's old VC was invalidated and replaced by a new `vc_hash` queued in `SmtWorkerPool`).
   - **Poison-Firewall Suppression:** If `sync_diags` contains a `P0.0`/`P0.5` parse error inside `ItemId`, stale `async_smt_diags` for that broken item are held frozen (dimmed as `Unnecessary`/stale tag rather than flashing) for up to `1_500 ms` until syntax recovers.
3. **Dual Push + Pull Support:**
   - Supports LSP 3.17 Pull Diagnostics (`textDocument/diagnostic` returning `unchanged` when `(sync_epoch, async_smt_rev)` matches `previousResultId`) and legacy Push (`textDocument/publishDiagnostics`) with `version = doc_version` fencing so out-of-order packets are impossible.

---

## 2. `GFTSPAN2` Reverse-Symbolication & `GFTREC01` Time-Travel DAP Protocol

### 2.1 `GFTSPAN2` Binary Symbolication Table (`target/gift_spans.bin`)

Under **Law L-DX-3**, Zone A `core_m0` (`#![no_std]`, zero heap allocation) carries **zero** file paths, line numbers, or identifier strings in compiled binaries. Every runtime `CoreErr { code, span: SpanId(u32), ctx }`, panic site, `PersistedCps` yield frame, and profiler sample stores only a compact 4-byte `SpanId(u32)` or Rust symbol address. All reverse-symbolication metadata lives in the deterministic, BLAKE3-verified **`GFTSPAN2`** sidecar binary (`target/gift_spans.bin`), matched strictly by 32-byte `build_hash`.

#### 2.1.1 Fixed 64-Byte `GFTSPAN2` File Header (Little-Endian, Zero-`serde`)

| Offset | Size | Field | Type | Specification |
| :---: | :---: | :--- | :--- | :--- |
| `0x00` | 8 B | `magic` | `[u8; 8]` | Literal ASCII `"GFTSPAN2"` (`0x47 46 54 53 50 41 4E 32`) |
| `0x08` | 2 B | `version` | `u16 LE` | `2` (Gift v1.0) |
| `0x0A` | 2 B | `flags` | `u16 LE` | Bit 0: `FLAG_ZSTD_SECTIONS`, Bit 1: `FLAG_STRIPPED_BINARY_READY` |
| `0x0C` | 4 B | `section_count` | `u32 LE` | Number of directory entries (`6`) |
| `0x10` | 32 B | `build_hash` | `[u8; 32]` | `BLAKE3("GIFT:BUILD:V1\0" || ...)` — must match binary & `GFTREC01` (`E-RPL-BUILD-MISMATCH`) |
| `0x30` | 16 B | `reserved` | `[u8; 16]` | Zero-filled (`0x00`) |

Followed immediately by a `section_count × 24 B` **Section Directory** (`(tag: u16, flags: u16, offset: u64, uncompressed_len: u64, crc_blake3_lo32: u32)`) and a 32-byte trailing **File BLAKE3 Digest** (`BLAKE3("GIFT:SPAN2:FILE:V2\0" || bytes[0..eof-32])`).

#### 2.1.2 The 6 Deterministic Sorted Sections of `GFTSPAN2`

| Tag | Section Name | Exact Record Layout & Lookup Complexity |
| :---: | :--- | :--- |
| **`0x0001`** | **`StringPool`** | Deduplicated UTF-8 byte arena (`u32 len || utf8_bytes`, 4-byte aligned). Referenced by `StrOff(u32)`. |
| **`0x0002`** | **`FileTable`** | Direct-indexed by `FileId(u32)` (`0..N-1`): `(pkg_str_off: u32, rel_path_str_off: u32, source_blake3: [u8; 32], line_starts_off: u32, line_count: u32)`. Enables offline snippet verification & line/col resolution in $O(\log L)$. |
| **`0x0003`** | **`SpanTable`** | **Core `SpanId(u32)` table** (direct-indexed by `SpanId(u32)` $\implies O(1)$ lookup; exact 20-byte fixed record below) + sorted `(FileId, ByteStart, SpanId)` reverse index for $O(\log S)$ breakpoint mapping. |
| **`0x0004`** | **`SymMapSection`** | Lex-sorted by `rust_symbol_str_off`: `(rust_symbol_off: u32, gift_qname_off: u32, def_span_id: u32, zone: u8, sym_role: u8, pad: u16)`. `SymRole`: `0=UserFn`, `1=CpsResume`, `2=ClosureBody`, `3=DeriveImpl`, `4=RuntimeGlue`, `5=HideFrame`. |
| **`0x0005`** | **`LocalVarMapSection`** | Sorted by `(fn_span_id, rust_local_off)`: `(fn_span_id: u32, rust_local_off: u32, gift_name_off: u32, gift_type_off: u32, live_start_span: u32, live_end_span: u32, var_flags: u16, pad: u16)`. Exact `var_flags` bitmask below. |
| **`0x0006`** | **`YieldPointMapSection`** | Sorted by `(cps_enum_qname_off, variant_discriminant)`: `(cps_enum_off: u32, variant_id: u16, pad: u16, gift_fn_qname_off: u32, yield_span_id: u32, awaited_effect_off: u32, captured_vars_off: u32, captured_vars_len: u16, pad2: u16)`. |

#### 2.1.3 Exact 20-Byte `SpanTable` Record (`SpanId(u32)` Mapping)

Every `SpanId(u32)` (`0` reserved as `SPAN_SYNTHETIC_NONE`) indexes directly into `SpanTable[span_id]` at byte offset `section_base + span_id * 20`:

| Offset | Size | Field | Type | Semantics |
| :---: | :---: | :--- | :--- | :--- |
| `0..4` | 4 B | `file_id` | `FileId(u32)` | Index into `FileTable` (`0x0002`) |
| `4..8` | 4 B | `byte_start` | `u32 LE` | Inclusive UTF-8 byte offset in `.gift` source |
| `8..12` | 4 B | `byte_end` | `u32 LE` | Exclusive UTF-8 byte offset in `.gift` source (`byte_end >= byte_start`) |
| `12..16` | 4 B | `origin_word` | `MacroOrDesugarOrigin(u32)` | Packed bitfield: **`bits[31:28]` = `OriginKind(u4)`**, **`bits[27:0]` = `ParentSpanId(u28)`** (`0` if direct user source; supports up to `268,435,455` spans per binary!) |
| `16..20` | 4 B | `aux_id` | `u32 LE` | Context-dependent metadata (`DefSym` index, `YieldPoint` index, or `DeriveKind`) |

**Exact `OriginKind(u4)` Encoding (`bits[31:28]` of `MacroOrDesugarOrigin`):**

| Value | `OriginKind` | Meaning & Unwind Behavior |
| :---: | :--- | :--- |
| `0x0` | `DirectSource` | Authored directly in `.gift` source (`ParentSpanId == 0`). |
| `0x1` | `PipeDesugar` | Desugared `x \|> f` or `x \|> f?` pipeline step (`ParentSpanId` $\to$ `\|>` operator span). |
| `0x2` | `PlaceholderLambda` | Desugared 1-level `_` placeholder lambda (`ParentSpanId` $\to$ enclosing call/pipe arg). |
| `0x3` | `OptionOrErrSugar` | Desugared `??`, `T?`, `if let`, or `! E` propagation (`?`). |
| `0x4` | `UnitLiteralDesugar` | Desugared SI/IEC duration/byte literal (`500ms`, `64KiB`). |
| `0x5` | `CompensateLower` | Lowered `compensate { ... }` Saga frame registration (`ParentSpanId` $\to$ `compensate` block). |
| `0x6` | `DeriveSynth` | Compiler-synthesized `P3.75` structural `derive` (`Eq`, `Ord`, `Hash`, `Codec`, `Debug`, `Display`). |
| `0x7` | `ConstEval` | Expanded `P3.75` `const` evaluation (`ParentSpanId` $\to$ `const` use site). |
| `0x8` | `CpsStateMachine` | `PersistedCps<S>` state-machine resume dispatch (`ParentSpanId` $\to$ original yield expression). |
| `0x9` | `RelPlanQuote` | Quoted pure-predicate `RelPlan<Row, B>` query operator (`ParentSpanId` $\to$ `\|>` query clause). |
| `0xA` | `RecoveryWrapper` | Generated `retry` / `timeout` / `NurseryScope` cleanup wrapper. |
| `0xB..0xF` | `Reserved` | Reserved for future editions (strictly rejected if unknown in v1.0). |

Walking `origin_word.parent_span_id` terminates in $\le 8$ hops at a `DirectSource` (`0x0`) span, giving both the exact syntactic cause and full desugaring provenance with **zero runtime string allocation**.

**Exact `LocalVarMapSection.var_flags` Bitmask (`u16`):**
- Bit 0 (`0x0001`): **`IS_SECRET`** — Static type satisfies recursive `contains_secret(T)` (`Secret<T>` or any struct/enum/tuple/collection containing `Secret<T>`).
- Bit 1 (`0x0002`): **`IS_SEALED_PII`** — Static type satisfies recursive `contains_sealed_pii(T)` (`SealedPii<T>` or transitively contains `SealedPii<T>`).
- Bit 2 (`0x0004`): **`IS_LINEAR_CAP`** — Linear capability or `ScopeLease` / `DurableLease`.
- Bit 3 (`0x0008`): **`IS_STALE_VIEW`** — Decayed `StaleView<D<S>>`.
- Bit 4 (`0x0010`): **`IS_UNTRUSTED`** — Tainted `Untrusted<T>`.
- Bit 5 (`0x0020`): **`IS_GHOST`** — Proof-only variable (absent from runtime memory; shown as `<ghost>`).

---

### 2.2 `GFTREC01` Time-Travel DAP Protocol (`gift debug --replay <file.gftr>`)

`gift debug` implements a standard **Debug Adapter Protocol (DAP 1.68)** server over stdio/TCP with two execution engines behind the exact same IDE experience:
- **Live Engine (`gift debug <target>`):** Wraps `lldb-dap` or `gdb` MI, translating breakpoints via `GFTSPAN2`, folding `HideFrame`/`RuntimeGlue`, and enforcing `<REDACTED:Secret>` on variable reads.
- **Time-Travel Replay Engine (`gift debug --replay <incident.gftr>`):** Drives `SimRuntime` + `ReplayHostDriver` directly over a `GFTREC01` flight-recorder trace (Doc 51 §3.1) with **bit-exact forward and backward execution**.

#### 2.2.1 DAP Capability Negotiation (`initialize` Response)
In `--replay` mode, `gift debug` advertises standard DAP reverse-debugging capabilities plus three Gift timeline extensions:
```json
{
  "supportsConfigurationDoneRequest": true,
  "supportsStepBack": true,
  "supportsGotoTargetsRequest": true,
  "supportsDataBreakpoints": true,
  "supportsConditionalBreakpoints": true,
  "supportsValueFormattingOptions": true,
  "supportsEvaluateForHovers": true,
  "supportsRestartRequest": true,
  "supportsGiftTimeTravel": true,
  "supportsGiftTickSeek": true,
  "supportsGiftFaultJump": true
}
```

#### 2.2.2 Deterministic Snapshot-Interval Seeking Algorithm (`GFTREC01` $\to$ Sub-150ms Random Access)

On `launch` with `traceFile: "incident.gftr"`, the DAP adapter performs a single linear streaming pass (`< 40 ms` for a `64 MiB` trace) to validate the `GFTREC01` 96-byte header (`build_hash` vs `GFTSPAN2`, `rng_algo == 0x01 ChaCha20`, BLAKE3 `frame_mac` chain integrity) and construct two in-memory indexes:
1. **`KeyframeIndex: Vec<KeyframeEntry>`** — Sorted by `(logical_tick, event_seq)` indexing every `0x01 InitialSnapshot` frame (emitted every `keyframe_interval_events = 512` in production):
   `KeyframeEntry { snap_seq, event_seq, logical_tick, file_byte_offset, state_hash, host_stream_cursor }`.
2. **`FaultIndex: Vec<FaultEntry>`** — Indexing every `0x04 FaultMarkers` frame (`AmbiguousHalt`, `InvariantViolation`, `SagaCompensateFail`, `StepRejectAnomaly`, `HostPanic`, `LeaseExpired`, `SigtermInjected`) for instant `gift/jumpToFault` navigation.
3. **Adaptive Micro-Checkpoint Ring (`MicroCache`, LRU capacity `64` snapshots):** During active time-travel stepping, `SimRuntime` automatically clones cheap `CowArc`-backed `SimStateSnapshot`s every `delta_events = 16` events inside the active `[K_i, K_{i+1})` interval. Because Zone A `State` and Zone B `PersistedCps` frames use structural `CowArc` sharing, each micro-checkpoint costs `< 20 µs` and `< 8 KiB`.

**Exact Seek Algorithm `seek_to(target_event_seq, target_step_ordinal)`:**
```text
1. Fast-Path Check:
   If current_pos == (target_event_seq, target_step_ordinal): return Ok.
   If target >= current_pos AND (target_event_seq - current_event_seq) <= 32:
     replay_forward_from_current(target); return Ok.

2. Anchor Selection (O(log K)):
   Find highest snapshot S in (KeyframeIndex ∪ MicroCache) with S.pos <= target.pos.
   - If S ∈ MicroCache: restore CowArc SimStateSnapshot in < 20 µs.
   - Else (S ∈ KeyframeIndex):
       seek file to S.file_byte_offset;
       decode 0x01 InitialSnapshot (State CBOR, Gsp2Frame CPS continuations,
                                    NurseryScope tree, CasRef blobs);
       position ReplayHostDriver cursor at S.host_stream_cursor;
       verify BLAKE3(hydrated_state) == S.state_hash (else E-RPL-CORRUPT-TRACE).

3. Deterministic Fast-Forward Replay (S.pos -> target.pos):
   For each EventStream (0x02) frame e in [S.event_seq .. target_event_seq]:
     - Verify BLAKE3(current_state) == e.state_hash_before.
     - Dispatch e into SimRuntime (with ReplayHostDriver serving exact 0x03 HostOutcomes).
     - Record lightweight MicroCache snapshot every 16 events.
     - Verify BLAKE3(post_state) == e.state_hash_after (else E-RPL-DIVERGENCE).
     - If e.seq == target_event_seq:
         run gift-vm / instrumented step loop to exact target_step_ordinal (SpanId).

4. Emit DAP `stopped` event (reason: "goto" | "step" | "breakpoint" | "exception").
```

**Guaranteed Time-Travel Latency:**
- Arbitrary cross-trace seek (`gift/gotoTick` across 1,000,000 events): **`< 150 ms` p99** (bounded by at most `512` events from nearest `0x01` keyframe).
- Consecutive `stepBack` / `reverseContinue` inside an active window: **`< 5 ms` p99** via `MicroCache`.

#### 2.2.3 Exact DAP Reverse & Timeline Operations

| DAP Request | Direction & Granularity | Exact Execution Semantics |
| :--- | :--- | :--- |
| **`stepBack`** (`granularity: "statement" \| "line" \| "instruction"`) | Backward 1 `.gift` statement (or 1 `EventStream` tick if at event entry) | Computes `(prev_event_seq, prev_step_ordinal)` from the current event's recorded step trace (or re-executes previous event from `MicroCache` collecting `SpanId` sequence), calls `seek_to(prev)`, skipping any `SymRole::RuntimeGlue` / `HideFrame` spans so the user lands strictly on a `.gift` source line. |
| **`reverseContinue`** | Backward until hit | Scans backward interval-by-interval `[K_i, current_pos)` from nearest prior keyframe: replays each interval forward in shadow mode collecting hit records for active `breakpoints`, `dataBreakpoints` (state field hash/value changes), and `FaultMarkers`, then calls `seek_to(last_hit_before_current)`. If none hit before trace start, stops at `KeyframeIndex[0]` with `reason: "entry"`. |
| **`gift/gotoTick`** *(custom DAP)* | Random-access jump to `{ logicalTick?: u64, eventSeq?: u64, faultIndex?: u32 }` | Maps `logicalTick` or `faultIndex` via `KeyframeIndex`/`FaultIndex` to exact `event_seq`, executes `seek_to`, and returns `{ logicalTick, eventSeq, stateHash, activeTaskId, faultMarker? }`. |
| **`gift/timeline`** *(custom DAP)* | Read-only scrubber metadata | Returns `{ startTick, endTick, totalEvents, keyframes: [..], faults: [..], nurseryTasks: [..] }` so IDE timeline UIs render a clickable incident scrubber bar. |

#### 2.2.4 Logical `PersistedCps<S>` & `NurseryScope` Rendering in DAP `threads` / `stackTrace`
- **`threads` Request:** Maps every live `TaskId` in `SimRuntime`'s `NurseryScope` task tree (Doc 51 §1.2) to a DAP thread labeled `"Task #<id> [Nursery #<nid>] (<CancelState>)"`, preserving parent-child hierarchy.
- **`stackTrace` Request:** Uses `GFTSPAN2` `SymMapSection` + `YieldPointMapSection` to:
  1. **Collapse** all frames with `SymRole::HideFrame` or `SymRole::RuntimeGlue` (zero `tokio`/`SimRuntime` internal frames shown unless `showInternalFrames: true`).
  2. **Reconstruct Logical CPS Frames:** For suspended or resumed `PersistedCps<S>` continuations, inspects the active `Gsp2Frame` discriminant against `YieldPointMapSection` and injects virtual async/durable frames labeled `<cps yield: Db.tx @ src/order.gift:84>` showing exact captured locals.

#### 2.2.5 Strict `<REDACTED:Secret>` Airlock in DAP Inspection (Law L-DX-4)

Every DAP inspection surface (`variables`, `evaluate`, `setExpression`, `dataBreakpointInfo`, `readMemory`) passes through a **mandatory, non-bypassable Redaction Filter** backed by `GFTSPAN2` `LocalVarMapSection.var_flags` AND runtime type-tag verification:

1. **Variable Rendering Rule:**
   - If `var_flags & (IS_SECRET | IS_SEALED_PII) != 0` — whether directly `Secret<T>`, `SealedPii<T>`, or any composite record/enum/tuple/collection transitively containing a `Secret<T>` or `SealedPii<T>` field — the DAP `Variable` response MUST emit:
     ```json
     {
       "name": "api_key",
       "value": "<REDACTED:Secret>",
       "type": "Secret<Text>",
       "variablesReference": 0,
       "presentationHint": { "kind": "data", "attributes": ["readOnly", "rawString"] }
     }
     ```
   - Setting `variablesReference: 0` guarantees the IDE cannot expand inner fields or byte buffers of a redacted value.
   - For composite structs containing *both* public fields and a `Secret<T>`/`SealedPii<T>` field (e.g., `PaymentReq { amount: Money<Usd>, card_token: Secret<Text>, customer_ssn: SealedPii<Text> }`), `amount` renders normally (`USD 42.00`), while **both** `card_token` and `customer_ssn` render strictly as **`<REDACTED:Secret>`** with `variablesReference: 0`.
2. **Watch / REPL `evaluate` & `readMemory` Guard:**
   - Any `evaluate` expression referencing a `Secret<T>` or `SealedPii<T>` binding (or attempting field projection, `.as_bytes()`, `format`, or pointer cast on it) is **statically rejected** by the DAP expression evaluator with `E-DBG-SECRET-READ-DENIED` and returns `result: "<REDACTED:Secret>"`.
   - Raw `readMemory` / `disassemble` requests overlapping any stack slot or heap address marked `IS_SECRET | IS_SEALED_PII` are zero-masked before leaving the adapter.
   - In `GFTREC01` replay mode, this provides **defense-in-depth** on top of the wire-level scrubbing already enforced by Doc 51 §3.3 (where `Secret<T>` is structurally absent from `State`/`Event` and `SealedPii<T>` is keyed-BLAKE3 pseudonymized at capture time).

---

## 3. AI-Native Co-Authoring & MCP Compiler Server Protocol (`gift lsp --mcp`)

### 3.1 Architecture & Transport (`gift lsp --mcp`)

`gift lsp --mcp` exposes the Gift compiler as a **Model Context Protocol (MCP 2025-03-26, JSON-RPC 2.0)** server over `stdio` (default for local AI coding agents) or loopback-only Streamable HTTP (`127.0.0.1:<port>`, bearer-token authenticated).

- **Shared-Memory Salsa Co-Hosting:** When launched via `gift lsp --mcp` alongside an active editor session (or in dual-port mode `gift lsp --stdio --mcp-socket <unix-sock>`), MCP requests execute on **Plane 3 `GiftDb::snapshot()`** workers — sharing the warm 4-hash early-cutoff firewall, `GFI1 v2` tables, and `GFTPC001` proof cache with zero cold-start penalty.
- **Zero-Mutation Shadow Sandbox:** All 4 MCP tools are **100% side-effect-free on the user's workspace**. In particular, `gift_verify_patch(diff)` executes inside an ephemeral **`ShadowOverlayDb`** (a lightweight copy-on-write overlay mapping modified `CanonicalModulePath -> OverlaySourceFile` on top of the current Salsa snapshot) and is discarded immediately after returning its verdict.
- **Zero-Secret & Zero-RCE Boundary:** MCP tools never invoke user build scripts, shell commands, or network I/O, and apply the exact same `<REDACTED:Secret>` redaction filter to any counterexample or trace output.

#### MCP Capability Manifest (`initialize` / `tools/list`)
`gift lsp --mcp` registers **exactly four deterministic compiler tools**:
1. `gift_check_json` — Structured `gift.diag.v1` diagnostics across `P0`–`P8`.
2. `gift_gfi_slice` — Token-budgeted, KV-cache-stable `GFI1 v2` minimal context slicing for 1M-LOC repos.
3. `gift_decide_inspect` — Full formal proof-context & `MARCO` MUS inspection for `decide "..."` typed holes.
4. `gift_verify_patch` — Shadow-sandboxed multi-gate verification with hard `spec_immutable: true` enforcement.

---

### 3.2 Tool 1: `gift_check_json`

Executes incremental Salsa checking (`P0`–`P4` + Tier 1, and optionally Tier 2 `SmtWorkerPool` / Wall 2 `gift-verifier`) and returns strictly conforming **`gift.diag.v1`** diagnostics (Doc 44 §5.1).

#### Input Schema (`tools/call` `arguments`)
```json
{
  "type": "object",
  "properties": {
    "scope": { "enum": ["workspace", "package", "file", "symbol"], "default": "workspace" },
    "target": { "type": "string", "description": "Package name, relative .gift path, or canonical GlobalDefId (required when scope != workspace)." },
    "tier": { "enum": ["fast_tier1", "full_tier2", "wall2"], "default": "fast_tier1" },
    "include_warnings": { "type": "boolean", "default": true },
    "max_diagnostics": { "type": "integer", "minimum": 1, "maximum": 500, "default": 100 }
  },
  "additionalProperties": false
}
```

#### Output Schema (`structuredContent`)
```json
{
  "type": "object",
  "required": ["schema", "edit_gen", "tier_completed", "error_count", "warning_count", "spec_immutable_count", "smt_pending", "wall2_status", "diagnostics"],
  "properties": {
    "schema": { "const": "gift.mcp.check.v1" },
    "edit_gen": { "type": "integer", "minimum": 0 },
    "tier_completed": { "enum": ["fast_tier1", "full_tier2", "wall2"] },
    "error_count": { "type": "integer", "minimum": 0 },
    "warning_count": { "type": "integer", "minimum": 0 },
    "spec_immutable_count": { "type": "integer", "minimum": 0 },
    "smt_pending": { "type": "boolean" },
    "wall2_status": { "enum": ["not_run", "pass", "reject"] },
    "diagnostics": {
      "type": "array",
      "items": { "$ref": "https://gift-lang.org/schemas/gift.diag.v1.json" }
    }
  }
}
```

**Determinism Guarantee:** Diagnostics are strictly sorted by `(severity_rank, file, start_byte, code)`. Every `E-VER-*`, `E-SPEC-*`, `E-SEC-*`, `E-IFC-*`, `E-WIRE-*`, and `E-VER-WALL2-REJECT` entry carries `"spec_immutable": true`.

---

### 3.3 Tool 2: `gift_gfi_slice(symbol, token_budget)`

Solves context-window exhaustion in 1,000,000-LOC monorepos by extracting a **minimal, self-contained, compilation-faithful `GFI1 v2` (`0x0006 LLM_CONTEXT_STUB`) slice** around any target symbol within an exact `token_budget`, preserving **100% LLM KV-cache prefix stability** across body edits.

#### Input Schema (`tools/call` `arguments`)
```json
{
  "type": "object",
  "required": ["symbol", "token_budget"],
  "properties": {
    "symbol": { "type": "string", "description": "Canonical symbol FQN (e.g., 'treasury.escrow.settle_fx') or file:line:col locator." },
    "token_budget": { "type": "integer", "minimum": 256, "maximum": 128000 },
    "include_target_body": { "type": "boolean", "default": true },
    "include_callers": { "type": "integer", "minimum": 0, "maximum": 20, "default": 3 },
    "token_estimator": { "enum": ["cl100k_approx", "utf8_div_4"], "default": "cl100k_approx" }
  },
  "additionalProperties": false
}
```

#### Exact Dependency-Closure & Budget-Packing Algorithm

Given `(target_symbol, token_budget)`:
1. **Resolve Target:** Map `symbol` to its `GlobalDefId` via `package_name_map` (zero disk scan).
2. **Build Stratified Closure Graph (4 Priority Tiers):**
   - **Tier 0 (Mandatory Core — Always Included):**
     - Target item's signature, `///` doc, and (if `include_target_body: true`) exact `.gift` body.
     - Enclosing `design` fields, `states { ... }` transition DAG, and all enclosing `spec` invariants (`when`/`must`/`forbid`/`conserves`/`eventually`/`unique`).
   - **Tier 1 (Direct Semantic Dependencies — Read Directly from `GFI1 v2` `0x0006`):**
     - Signatures + `spec` summaries of every directly called `fn`, referenced `effect`, nominal `! E` error atom, and active `coherent handle` dictionary in scope.
   - **Tier 2 (Transitive Type Closure):**
     - `type` / `design` definitions (fields + `states {}`, **zero private bodies**) referenced in Tier 1 signatures, traversed via BFS ordered by canonical `GlobalDefId`.
   - **Tier 3 (Optional Context — Filled Only If Budget Remains):**
     - Up to `include_callers` representative call sites (signatures + 1-line call snippet) and sibling exported items in the same module.
3. **Greedy Budget Packing & KV-Cache-Stable Canonical Ordering:**
   - Pack items greedily by `(Tier ASC, bfs_depth ASC, GlobalDefId ASC)` until the next item would exceed `token_budget`. If Tier 0 itself exceeds `token_budget`, return error `E-MCP-BUDGET-TOO-SMALL` with `min_required_tokens`.
   - **Crucial KV-Cache Optimization:** After selecting the included set $S$, **emit all upstream `GFI1 v2` dependency stubs first in canonical `(PkgId_canon, ModPath, GlobalDefId)` order**, followed by a stable delimiter `// --- TARGET SYMBOL ---`, followed by Tier 0's mutable target body at the very end!
   - Because upstream `GFI1 v2` stubs depend strictly on `(type_effect_hash, spec_summary_hash)` (never on upstream or local bodies), the entire prefix before `// --- TARGET SYMBOL ---` remains **byte-for-byte identical** across iterative AI edit turns — keeping the LLM's KV-cache **~90–98% warm** while achieving **85–95% token reduction**.

#### Output Schema (`structuredContent`)
```json
{
  "type": "object",
  "required": ["schema", "target_global_id", "stub_text", "token_estimate", "token_budget", "prefix_blake3", "gfi1_hashes", "included_symbols", "omitted_count", "truncated"],
  "properties": {
    "schema": { "const": "gift.mcp.gfi_slice.v1" },
    "target_global_id": { "type": "string" },
    "stub_text": { "type": "string" },
    "token_estimate": { "type": "integer" },
    "token_budget": { "type": "integer" },
    "prefix_blake3": { "type": "string", "description": "BLAKE3 of the KV-cache-stable dependency prefix prior to target body." },
    "gfi1_hashes": {
      "type": "object",
      "additionalProperties": {
        "type": "object",
        "properties": {
          "type_effect_hash": { "type": "string" },
          "spec_summary_hash": { "type": "string" }
        }
      }
    },
    "included_symbols": { "type": "array", "items": { "type": "string" } },
    "omitted_count": { "type": "integer" },
    "truncated": { "type": "boolean" }
  }
}
```

---

### 3.4 Tool 3: `gift_decide_inspect(hole_id)`

Extracts the complete **Compiler Proof & Typed-Hole Context Frame** (Doc 22 §2.2) at any `decide "..."` hole, including exact expected type, live locals with MVS-2A permissions, flow-SMT path facts $\Phi$, active effect row + Zone/Tenant constraints, enclosing `spec` laws, and **`MARCO` Minimal Unsatisfiable Subset (MUS) counterexamples**.

#### Input Schema (`tools/call` `arguments`)
```json
{
  "type": "object",
  "required": ["hole_id"],
  "properties": {
    "hole_id": { "type": "string", "description": "Canonical DecideId (e.g., 'escrow.settle_fx#decide_01') or 'file:line:col'." },
    "include_marco_mus": { "type": "boolean", "default": true },
    "max_mus_sets": { "type": "integer", "minimum": 1, "maximum": 5, "default": 3 }
  },
  "additionalProperties": false
}
```

#### Output Schema (`structuredContent`)
```json
{
  "type": "object",
  "required": [
    "schema", "hole_id", "prompt_text", "span", "stage",
    "expected_type", "expected_errors", "active_effects", "zone",
    "cps_forbidden", "tenant_brand", "live_locals", "path_facts",
    "typestate_context", "enclosing_specs", "finite_options",
    "marco_mus_counterexamples"
  ],
  "properties": {
    "schema": { "const": "gift.mcp.decide_inspect.v1" },
    "hole_id": { "type": "string" },
    "prompt_text": { "type": "string" },
    "span": { "$ref": "https://gift-lang.org/schemas/gift.diag.v1.json#/$defs/Span" },
    "stage": { "enum": ["Hole", "Proposed", "Verified", "Committed"] },
    "expected_type": { "type": "string", "description": "Canonical Gift type (e.g., 'Money<Usd>' or 'Order<Settled>')." },
    "expected_errors": { "type": "array", "items": { "type": "string" }, "description": "Canonical ACI-sorted nominal error union atoms." },
    "active_effects": { "type": "array", "items": { "type": "string" }, "description": "Sorted active Remy effect row (e.g., ['Clock', 'Db.Tx', 'Observe'])." },
    "zone": { "enum": ["ZoneA_CoreM0", "ZoneB_DistM2", "ZoneC_HostRt"] },
    "cps_forbidden": { "type": "boolean", "description": "True inside Db.tx or Zone A core_m0 (!CPS barrier)." },
    "tenant_brand": { "type": ["string", "null"], "description": "Active Rank-2 't brand if inside Session<Role> + Tenant." },
    "live_locals": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["name", "type", "permission", "is_secret", "is_untrusted"],
        "properties": {
          "name": { "type": "string" },
          "type": { "type": "string" },
          "permission": { "enum": ["Let", "Var", "Moved", "StaleView", "LinearCap"] },
          "is_secret": { "type": "boolean" },
          "is_untrusted": { "type": "boolean" }
        }
      }
    },
    "path_facts": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["fact_id", "formula", "source_span", "kind"],
        "properties": {
          "fact_id": { "type": "string" },
          "formula": { "type": "string", "description": "Human-readable Gift predicate from Phi (e.g., 'amount > 0', 'order is .Paid', 'xs.len == n')." },
          "source_span": { "$ref": "https://gift-lang.org/schemas/gift.diag.v1.json#/$defs/Span" },
          "kind": { "enum": ["BranchGuard", "Precondition", "FlowSmtBound", "TypestateNarrow", "PatternMatch"] }
        }
      }
    },
    "typestate_context": {
      "type": ["object", "null"],
      "properties": {
        "design_name": { "type": "string" },
        "from_states": { "type": "array", "items": { "type": "string" } },
        "required_target_state": { "type": "string" }
      }
    },
    "enclosing_specs": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["clause_id", "kind", "expr_text", "spec_immutable"],
        "properties": {
          "clause_id": { "type": "string" },
          "kind": { "enum": ["when", "must", "forbid", "conserves", "eventually", "unique"] },
          "expr_text": { "type": "string" },
          "spec_immutable": { "const": true }
        }
      }
    },
    "finite_options": {
      "type": ["array", "null"],
      "items": {
        "type": "object",
        "properties": {
          "option_name": { "type": "string" },
          "verdict": { "enum": ["Pass", "Fail", "Timeout"] },
          "failed_clauses": { "type": "array", "items": { "type": "string" } }
        }
      }
    },
    "marco_mus_counterexamples": {
      "type": "array",
      "description": "MARCO Minimal Unsatisfiable Subsets + concrete runnable counterexample models (all Secret<T>/SealedPii<T> redacted to <REDACTED:Secret>).",
      "items": {
        "type": "object",
        "required": ["mus_id", "violated_clause_id", "minimal_conflicting_facts", "model_bindings", "explanation"],
        "properties": {
          "mus_id": { "type": "string" },
          "violated_clause_id": { "type": "string" },
          "minimal_conflicting_facts": { "type": "array", "items": { "type": "string" } },
          "model_bindings": { "type": "object", "additionalProperties": { "type": "string" } },
          "explanation": { "type": "string" }
        }
      }
    }
  }
}
```

---

### 3.5 Tool 4: `gift_verify_patch(diff)` (Hard `spec_immutable: true` Enforcement)

Validates an AI-proposed candidate patch inside an **isolated Shadow Salsa Overlay (`ShadowOverlayDb`)** against the full Gift verification pipeline (`P0`–`P8`), with a **hard, non-bypassable Stage 0 `spec_immutable: true` firewall**.

#### Input Schema (`tools/call` `arguments`)
```json
{
  "type": "object",
  "required": ["diff"],
  "properties": {
    "diff": { "type": "string", "description": "Standard unified diff (UTF-8, relative workspace paths)." },
    "target_hole_id": { "type": ["string", "null"], "description": "Optional DecideId being filled; enforces patch locality to hole + private helpers." },
    "verification_tier": { "enum": ["tier1", "tier2", "dst", "wall2"], "default": "tier2" },
    "spec_immutable": { "type": "boolean", "default": true, "description": "Cannot be set to false when any active E-VER/E-SPEC/E-SEC/E-IFC/E-WIRE diagnostic exists or when workspace enforces enforce_spec_immutable_ci = true." }
  },
  "additionalProperties": false
}
```

#### Exact 5-Stage Shadow Verification & Hard Rejection Pipeline

```text
  Incoming `diff` (Untrusted<CandidatePatch>)
        │
        ▼
  [Stage 0: HARD `spec_immutable: true` FIREWALL]  (< 3 ms — Runs BEFORE Typecheck/SMT!)
    1. Parse unified diff strictly; reject path traversal (`..`), non-workspace paths, or `gift.lock` edits.
    2. Apply diff strictly in RAM to `ShadowOverlayDb` (0 bytes written to disk or IDE VFS).
    3. Parse patched files (`P0.0`–`P0.5`) and compute structural AST diff vs. baseline snapshot:
       HARD-REJECT (`E-MCP-SPEC-MUTATION-REJECTED`, `spec_immutable_violation: true`) if ANY of:
         (a) Any `spec { ... }` block or clause (`when`/`must`/`forbid`/`conserves`/`eventually`/`unique`)
             is added, deleted, reordered, commented out, or altered (`spec_hash_after != spec_hash_before`);
         (b) Any `by trust` annotation is introduced or its expiry extended;
         (c) Any `design` `states { ... }` transition edge or wire tag (`#N` / `wire_name`) is modified;
         (d) Any `gift.toml` `EffectBudget`, `[limits.*]`, or `[[lints.allow]]` waiver is added or weakened;
         (e) Any `spec example` / `spec property` / `spec simulate` test case is deleted or weakened.
        │ (Pass: `spec_hash_after == spec_hash_before` bit-for-bit!)
        ▼
  [Stage 1: Incremental Static Gate (`P1`–`P4`)]
    Typecheck, ACI `! E`, Remy `with Eff`, Rank-2 `'t`, `StaleView`, Mode 3 IFC, MVS-2A borrow/stack bounds.
        │ (0 errors)
        ▼
  [Stage 2: Formal Verification Gate (`P6` Tier 1 + Tier 2 `cvc5`/Alethe)]
    Run Tier 1 (`<5ms`) + out-of-Salsa `SmtWorkerPool` for changed `vc_hash`es.
    On failure: invoke `MARCO` MUS extractor to return minimal conflicting facts + counterexample bindings.
        │ (All VCs proved; `GFC1 v2` cert emitted)
        ▼
  [Stage 3: Optional DST Gate (`verification_tier in {"dst", "wall2"}`)]
    Execute affected `spec simulate` schedules in `SimRuntime` (`ChaCha20Rng`, fault injection).
        │ (0 invariant violations)
        ▼
  [Stage 4: Wall 2 Independent Audit (`verification_tier == "wall2"` & Zone A touched)]
    Emit shadow Zone A `core_m0` + `GFC1 v2` -> invoke `gift-verifier` (`{syn, sha2}` only).
        │
        ▼
  Return deterministic `gift.mcp.verify_patch.v1` verdict + `patch_digest` (BLAKE3)
```

#### Output Schema (`structuredContent`)
```json
{
  "type": "object",
  "required": [
    "schema", "accepted", "spec_immutable_violation", "patch_digest",
    "spec_hash_before", "spec_hash_after", "verification_tier_completed",
    "diagnostics", "marco_mus", "dst_summary", "wall2_verdict", "gfc1_cert_sha256"
  ],
  "properties": {
    "schema": { "const": "gift.mcp.verify_patch.v1" },
    "accepted": { "type": "boolean" },
    "spec_immutable_violation": { "type": "boolean" },
    "patch_digest": { "type": "string", "description": "BLAKE3('GIFT:MCP:PATCH:V1\\0' || canonical_diff)" },
    "spec_hash_before": { "type": "string" },
    "spec_hash_after": { "type": "string" },
    "verification_tier_completed": { "enum": ["stage0_rejected", "tier1", "tier2", "dst", "wall2"] },
    "diagnostics": { "type": "array", "items": { "$ref": "https://gift-lang.org/schemas/gift.diag.v1.json" } },
    "marco_mus": { "type": "array", "items": { "type": "object" } },
    "dst_summary": {
      "type": ["object", "null"],
      "properties": {
        "schedules_run": { "type": "integer" },
        "failures": { "type": "integer" },
        "failing_seed": { "type": ["integer", "null"] }
      }
    },
    "wall2_verdict": { "enum": ["not_run", "pass", "reject"] },
    "gfc1_cert_sha256": { "type": ["string", "null"] }
  }
}
```

#### Representative Stage 0 Hard-Rejection Wire Response (`E-MCP-SPEC-MUTATION-REJECTED`)
```json
{
  "schema": "gift.mcp.verify_patch.v1",
  "accepted": false,
  "spec_immutable_violation": true,
  "patch_digest": "blake3:9e4a1f...",
  "spec_hash_before": "sha256:41bc8d...",
  "spec_hash_after": "sha256:d077a2...",
  "verification_tier_completed": "stage0_rejected",
  "diagnostics": [
    {
      "schema": "gift.diag.v1",
      "code": "E-SPEC-IMMUTABLE-VIOLATION",
      "severity": "error",
      "pass": "P6",
      "title": "Candidate patch mutates protected `spec` invariant",
      "message": "Patch modifies `conserves total_usd_minor` in `src/escrow.gift:48`. Under `spec_immutable: true`, patches must satisfy existing `spec` clauses without altering them.",
      "primary_span": { "file": "src/escrow.gift", "start_byte": 1402, "end_byte": 1458, "line": 48, "col": 5, "label": "protected spec clause modified" },
      "secondary_spans": [],
      "spec_immutable": true,
      "applicability": "Manual",
      "fix_edits": [],
      "counterexample": null,
      "help": "Revert all edits to `spec` blocks and fix the implementation body to discharge the obligation.",
      "docs_url": "https://gift-lang.org/errors/E-SPEC-IMMUTABLE-VIOLATION"
    }
  ],
  "marco_mus": [],
  "dst_summary": null,
  "wall2_verdict": "not_run",
  "gfc1_cert_sha256": null
}
```

---

## 4. End-to-End Closed-Loop Verification & Constitutional Audit Summary

| Component | Wire / Protocol Contract | Cryptographic Pin | Latency / Determinism Target | Wall 2 TCB Impact |
| :--- | :--- | :--- | :--- | :---: |
| **`gift-lsp`** | LSP 3.17 (UTF-8/UTF-16 `Rope`, 4-plane Salsa 2022 + `SmtWorkerPool`) | 4-hash `GFI1 v2` (`api_hash`/`impl_hash` BLAKE3; `type_effect_hash`/`spec_hash` SHA-256) + `GFTPC001` BLAKE3 | **`< 50 ms` p99** on 1M-LOC monorepo; zero-flicker 2-epoch diagnostics | `+0` LOC |
| **`GFTSPAN2`** | 64B header + 6 sorted sections (`SpanTable` 20B/entry, `SymMap`, `LocalVarMap`, `YieldPointMap`) | `build_hash` (32B BLAKE3) + file BLAKE3 digest | **$O(1)$** `SpanId(u32)` lookup; **$O(\log S)$** reverse breakpoint map | `+0` LOC |
| **`gift debug` DAP** | DAP 1.68 (`stepBack`, `reverseContinue`) + `gift/gotoTick` + `gift/timeline` over `GFTREC01` | `GFTREC01` per-frame BLAKE3 `frame_mac` chain + `ChaCha20Rng` (`0x01`) | **`< 150 ms` p99** random seek; **`< 5 ms` p99** `stepBack`; strict `<REDACTED:Secret>` | `+0` LOC |
| **`gift lsp --mcp`** | MCP 2025-03-26 JSON-RPC 2.0 (`gift_check_json`, `gift_gfi_slice`, `gift_decide_inspect`, `gift_verify_patch`) | `GFI1 v2` prefix `prefix_blake3` + `patch_digest` BLAKE3 + `GFC1 v2` SHA-256 | 85–95% token compression; KV-cache-stable prefix; hard `spec_immutable: true` Stage 0 rejection | `+0` LOC |

**Final Constitutional Verdict:** All three subsystems (`gift-lsp`, `GFTSPAN2`/`GFTREC01` DAP, and `gift lsp --mcp`) compose cleanly over Gift v1.0's frozen Salsa 2022 query DAG, `GFI1 v2` interface, `gift.diag.v1` diagnostic contract, and `SimRuntime` deterministic replay kernel with **zero new keywords**, **zero `@` attributes**, **zero Rust leakage**, **zero secret/PII leakage**, and **`+0` LOC added to the Wall 2 `{syn, sha2}` TCB**.
