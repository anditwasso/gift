# Gift Consolidated Architectural Decision Registry (`ADR-001` – `ADR-055`)

- **Doc ID**: `GIFT-ADR-REG-2026`
- **Format**: MADR v3.0 · ISO/IEC/IEEE 42010:2022 Clause 5.8
- **SSOT Layer**: `0` (Decision & Rationale Ledger)

---

## 1. Two-Dimensional Orthogonal Adjudication Legend

- **Decision Status**: `✅ Mainline Locked` | `⚡ Reserve (Rule 24 Gated)` | `⛔ Negative Ban` | `📜 Superseded`
- **Activation Phase**: `Phase 1 (Core v1.0)` | `Phase 2 (Scale-Up / v1.1)` | `Permanent`

---

## 2. Historical & Core Foundation Decisions (`ADR-001` – `ADR-042`)

| ADR Range | Domain | Status | Core Decision Summary & Pareto Rationale |
| :--- | :--- | :---: | :--- |
| **`ADR-001`–`ADR-013`** | `ai_repo` Exoskeleton & Governance | `✅ Mainline` | `G1–G10` falsification SOP, `Rule 34` 5-primitive M0 closure, `M0→M1` 5-Gate, Rust-Only M1+, Zero-AI-Inside-Compiler, `THEORY_PRESERVATION_MANIFEST.json`, `TransactionalKVStateGuard`, Weight/Metadata/MCP/LoRA supply-chain bans. |
| **`ADR-014`–`ADR-025`** | Core Compiler, Wire & Memory | `✅ Mainline` | 6-Stage Single-Spine pipeline, `GFTSPAN1`/`GFI1`/`GFC1` binary wire contracts, MVS-2A borrow-first + `#[repr(C, align(64))]`, Wall 2 de Bruijn minimal TCB (`{syn, sha2}`), `gift-vm` deterministic `wcf_upper` fuel, 16 KiB Zone A stack redline. |
| **`ADR-026`–`ADR-035`** | Numerics, Security & Distributed | `✅ Mainline` | Free abelian $\mathbb{Z}^7$ `unit` erasure, single-rounding `Decimal<S>`, SI-only `Duration` (ban `1d`), Mode 3 IFC/TINI `Secret<T>`, `Untrusted<T>` taint firewall, Zone C `catch_unwind`, `GFCBOR1` tombstone schema evolution, `PersistedCps<S>` & 4-way Outcome lattice. |
| **`ADR-036`–`ADR-042`** | Diagnostics, Tooling & ISO 42010 | `✅ Mainline` | 8-prefix / 65-code zero-jargon diagnostic constitution, MARCO/QuickXplain MUS slicing, Salsa 2022 4-hash `GFI1` early cutoff, `giftc docs-sync` 24-SVG deterministic AST projection, zero-`<script>` offline HTML atlas. |

---

## 3. Gift Surface Re-Architecture & Convergence Decisions (`ADR-043` – `ADR-055`)

| ADR ID | Title | Status | Phase | Rejected Alternatives & Formal Rationale |
| :--- | :--- | :---: | :---: | :--- |
| **`ADR-043`** | **3-Primitive Causal Reality Surface** | `✅ Mainline` | `Phase 1` | Collapsed 8-construct/30-keyword legacy surface into 3 Felleisen-irreducible primitives (`Entity+Law`, `Causal Rule`, `port`/`bind`), desugaring 100% losslessly onto Rule 34's 5 M0 kernel primitives (`+0` Wall 2 TCB). |
| **`ADR-044`** | **Frozen 12 Global + 3 Contextual Keywords** | `✅ Mainline` | `Phase 1` | Rejected 30–67 keyword Algol-68 bloat (`fn`/`let`/`var`/`design`/`spec`/`perform`/`with`). `-60.0%` keyword budget verified by `omega_pareto_proof`. |
| **`ADR-045`** | **Zero-`@` & Zero-Macro Surface** | `✅ Mainline` | `Phase 1` | Rejected Rust-style `@attr` soup and proc-macro RCE vectors; all comptime reflection runs inside air-gapped `gift-vm`. |
| **`ADR-046`** | **Zero-Turbofish `<T>` & Rank-1 HM** | `✅ Mainline` | `Phase 1` | Rejected full System F inference (Wells 1999 undecidable) and `::<T>` turbofish noise; locked Rank-1 HM + Dunfield–Krishnaswami bidirectional propagation with instantiation depth budget. |
| **`ADR-047`** | **Zero `+?`/`-?`/`*?` Flow-SMT Arithmetic** | `✅ Mainline` | `Phase 1` | **Supersedes** legacy explicit `+?`/`-?`/`*?` operator clutter; normal `+ - * / %` are statically proven safe and erased by Flow-SMT/Template-Polyhedra or fail closed in Zone A / lift in Zone B. |
| **`ADR-048`** | **Compiler-Synthesized Optimal Bitwidths (`u8..i128`)** | `✅ Mainline` | `Phase 1` | Eliminates manual `u8/u32/i64` sizing on entities; `always`/`keep`/`never` bounds synthesize optimal `#[repr(C)]` alignment-descending layouts (`8750–9375 bps` RAM savings verified live via `rustc -O3`). |
| **`ADR-049`** | **Mandatory `port` & Exported `entity` Boundary Signatures** | `✅ Mainline` | `Phase 1` | Resolves Wadler Attack 2 (global inference error-drift across module boundaries) while keeping 100% zero-annotation inference inside private rules. |
| **`ADR-050`** | **Entity-Only Mutation & Immutable External Params** | `✅ Mainline` | `Phase 1` | Resolves Hickey Attack 5; prevents aliasing action-at-a-distance while preserving clean MVS-2A NLL borrow compilation. |
| **`ADR-051`** | **Single-Level `_` Placeholder & `14`-Level Pratt** | `✅ Mainline` | `Phase 1` | Scopes `_` strictly to 1 call level to prevent ambiguous nested capture; single-eval ANF desugaring for chained inequalities `0 < x <= n`. |
| **`ADR-052`** | **3-Tier Proof Stratification (`P1/P2/P3`) & `GFC1` TV** | `✅ Mainline` | `Phase 1` | Balances mathematical certainty with compiler velocity: Lean 4.36.0 for TCB/semantics (`P1`), `GFC1 v2` Translation Validation for e-graph/SMT (`P2`), SplitMix64 3-way fuzzing for determinism (`P3`). |
| **`ADR-053`** | **Dual-Mode `{ ... }` Primary + Optional `:` Indent LL(1)** | `✅ Mainline` | `Phase 1` | Resolves Lattner Attack 1 (indent fragility on copy-paste/LLM output). Proved `FIRST({) ∩ FIRST(:) = ∅`, `CLOSE(}) ∩ CLOSE(DEDENT) = ∅`, `ll1ConflictCount = 0` in Lean 4 `Gift14` (37 thms). |
| **`ADR-054`** | **Single User-Facing Gift Language & Legacy IR Demotion** | `✅ Mainline` | `Phase 1` | Eliminates "Gift v1.0 vs Gift Ω" split. Only ONE user language exists (3 primitives / 12 keywords); legacy 30-keyword syntax is strictly `[INTERNAL COMPATIBILITY IR]` during unified frontend migration. |
| **`ADR-055`** | **5-Layer ISO/IEC/IEEE 42010 SSOT Doc Fusion & `ALG-19..26`** | `✅ Mainline` | `Phase 1→2` | Fuses all scattered milestone snapshots into 5 SSOT layers, expands `ALG-01..18` with `ALG-19..26` + `DEL-01..10` + `HB-06..08` for 100% lifecycle closure, and enforces `giftc docs-sync --verify-ssot`. |
