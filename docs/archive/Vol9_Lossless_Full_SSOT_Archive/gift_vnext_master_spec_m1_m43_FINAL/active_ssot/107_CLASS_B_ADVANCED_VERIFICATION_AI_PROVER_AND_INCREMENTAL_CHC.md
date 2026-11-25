# 107. Class B Advanced Verification: AI Prover (CEGIS v2), Incremental Cross-Commit CHC, Nonlinear Arithmetic & Lean 4 Exporter

**Document ID:** `107_CLASS_B_ADVANCED_VERIFICATION_AI_PROVER_AND_INCREMENTAL_CHC.md`  
**Milestone:** Milestone 43 — Class B Swappable Internals, Track B5 (`Gift v1.5 / v2.0`)  
**Status:** `DESIGN-LOCKED (CLASS B — SWAPPABLE INTERNAL)`  
**Scope:** Pure Design Specification (**Zero Implementation Code**). Defines the post-v1.0 Wall 1 verification intelligence frontier operating strictly outside Gift's frozen ~2,000 LOC Wall 2 `GFC1 v2` proof checker.  
**Wall 2 TCB Delta:** **`+0 LOC`**, **`+0` new opcodes**, **`+0` new dependencies** (strictly preserves `{syn, sha2}`, `SHA-256`-only Wall 2 hashing, $O(|V|+|E|)$ linear core checking, and $\le 16\,\text{KB}$ non-recursive stack bound).  
**Canonical Class A Dependencies:**
- `95_FORMAL_WALL2_TCB_SOUNDNESS_AND_GFC1_PROOF_KERNEL.md` (Theorems `W1`–`W3`, `GFC1 v2` Opcode Registry `0x01..0x19 + 0xFF`, Hash Partition)
- `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Registry & `E-VER-TCB-*` codes)
- `101_FORMAL_ARITHMETIC_DECIMAL_DIMENSIONS_AND_TOTALF64_PROOF.md` (`Decimal<S>`, `I256`, `TotalF64` exact semantics)
- `ADR-104` (Phase M1 Wall-2-First Lean 4 Mechanization), `ADR-117` (Wall 2 Topological-DAG Proof Kernel), `ADR-122` (Class A Bedrock Lock & Class B Freedom Boundary)

---

## 0. Executive Summary & The Zero-Trust Wall 1 / Wall 2 Firewall

Gift v1.0 (`edition = "2026"`) permanently froze the **Class A** verification firewall: the `M0-ANF` verification-condition (VC) canonicalizer, the `GFC1 v2` binary proof-carrying certificate calculus (`0x01..0x19`), the `GFI1 v2` modular interface contract, and the minimal Wall 2 (`gift-verifier`) kernel.

**Track B5** unlocks Gift's post-v1.0 (`v1.5 / v2.0`) verification intelligence frontier entirely inside **Class B (Swappable Wall 1 Internals)**. Every subsystem in this specification is **mathematically untrusted**: it may employ neural networks, distributed content-addressed caches, floating-point semidefinite programming (SDP) solvers, $\delta$-complete nonlinear procedures, or external theorem-prover exporters, yet it **cannot** weaken soundness by even a single bit. Every verification claim must still compile down to a flat, topological `GFC1 v2` DAG accepted by the unchanged Wall 2 kernel.

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                  WALL 1 — UNTRUSTED CLASS B INTELLIGENCE                     │
│  (Swappable in v1.5 / v2.0 — Arbitrary Complexity — Zero Soundness Trust)    │
│                                                                              │
│  ┌───────────────────────┐   ┌────────────────────────────────────────────┐  │
│  │ Pillar 2: Incremental │   │ Pillar 1: Neural-Guided AI CEGIS v2        │  │
│  │ Cross-Commit Cache    │◄─►│ • 50M–150M Specialized Invariant/Lemma LLM │  │
│  │ • L1 VC -> GFC1 (B3)  │   │ • Trained on Wall 2 Traces + MARCO MUS     │  │
│  │ • L2 Proof Fragments  │   │ • Bounded CTI Refinement (R_max = 4)       │  │
│  │ • L3 Spacer POB Warm  │   └────────────────────┬───────────────────────┘  │
│  └───────────┬───────────┘                        │                          │
│              │                                    ▼                          │
│              │           ┌────────────────────────────────────────────────┐  │
│              │           │ Tier 1 (In-Process <5ms) + Tier 2 (Z3/cvc5/    │  │
│              │           │ Spacer Pool) + Pillar 3 Nonlinear Backends     │  │
│              │           │ • SDP -> Exact Rationalization (0x0A PolyCone) │  │
│              │           │ • dReal Branch-and-Bound (0x0B IntervalCert)   │  │
│              │           │ • MetiTarski Envelopes (0x0B + 0x06 Farkas)    │  │
│              │           └────────────────────────┬───────────────────────┘  │
└──────────────┼────────────────────────────────────┼──────────────────────────┘
               │   Untrusted Candidate GFC1 v2      │
               ▼   (SHA-256 ast_fn + vc_sha256)     ▼
════════════════════════════════════════════════════════════════════════════════
  CLASS A FROZEN FIREWALL:  GFC1 v2 Wire Format (0x01..0x19)  [+0 LOC TCB]
════════════════════════════════════════════════════════════════════════════════
               │
               ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│               WALL 2 — FROZEN TRUSTED KERNEL (gift-verifier)                 │
│   ~2,000 LOC • {syn, sha2} Only • SHA-256 Only • O(|V|+|E|) • <=16KB Stack   │
│   Theorem W1: Wall2.verify(vc, cert) = Accept  ==>  M_std |= VC              │
└──────────────────────────────────────┬───────────────────────────────────────┘
                                       │  Verified (M0-ANF, VC, GFC1 v2)
                                       ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│            Pillar 4: Offline GFC1 v2 -> Lean 4 Proof-Term Exporter           │
│   (Untrusted Transpiler -> Independently Checked by Standard Lean 4 CIC)     │
│   Zero sorryAx • Zero native_decide • Regulatory / Aerospace / Central Bank  │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Track B5 Four-Pillar Summary

| Pillar | Subsystem | Primary Problem Solved | Wall 2 Wire Target | Wall 2 TCB Delta |
| :--- | :--- | :--- | :--- | :---: |
| **Pillar 1** | **AI CEGIS v2** (Neural Proof & Invariant Synthesis) | Automates loop invariants, `decreases` ranks, and lemma cuts that defeat pure SMT | Full `GFC1 v2` DAG (`0x01..0x19` + `InductionStep`) | `+0 LOC` |
| **Pillar 2** | **Incremental Cross-Commit CHC & Proof Caching** | Sub-second (<500ms) re-verification of 1M-LOC monorepos on single-function edits | `BLAKE3` cache key $\to$ `GFC1 v2` bytes re-checked by Wall 2 | `+0 LOC` |
| **Pillar 3** | **Nonlinear Polynomial & Transcendental Solvers** | Discharges AMM curves, pricing models, and Lyapunov control invariants | `0x0A PolyCone`, `0x0B IntervalCert`, `0x06 Farkas`, `0x02 Rup` | `+0 LOC` |
| **Pillar 4** | **Automated `GFC1 v2 -> Lean 4` Proof Exporter** | Independent third-party regulatory / DO-333 / central-bank proof auditability | Reads frozen `GFC1 v2`; emits standalone `.lean` proof terms | `+0 LOC` |

---

## 1. Architectural Invariants & Orchestration Pipeline

### 1.1 Soundness Invariance Under Class B Evolution

**Corollary B5.1 (Zero-Trust Soundness Preservation — Direct Consequence of Theorem `W1`, Doc 95).**  
Let $\mathcal{P}_{\text{B5}}$ denote any composition of Track B5 components (AI CEGIS v2 weights, local/remote proof caches, numerical SDP/dReal/MetiTarski backends, and proof-fragment stitchers). For any `M0-ANF` verification condition $\mathrm{VC}$ and any output byte stream $\mathrm{cert} = \mathcal{P}_{\text{B5}}(\mathrm{VC})$:

$$\mathsf{Wall2.verify}(\mathrm{VC}, \mathrm{cert}) = \mathsf{Accept} \;\implies\; \mathcal{M}_{\text{std}} \models \mathrm{VC}$$

holds unconditionally, even if $\mathcal{P}_{\text{B5}}$ is arbitrarily buggy, non-deterministic, numerically imprecise, or adversarially compromised. Under `--strict` and `--release`, `FLAG_ALLOW_DEV_HOLES` MUST be `0` and opcode `0xFF DevHole` is unconditionally rejected.

### 1.2 Unified Five-Tier Wall 1 Verification Pipeline

Track B5 organizes Wall 1 into a strict latency-ordered escalation ladder. Every tier terminates either by producing a `GFC1 v2` certificate (immediately validated by Wall 2) or by escalating to the next tier on budget exhaustion:

| Tier | Component | Latency Budget (p95) | Target Obligation Share | Cache / Artifact Output |
| :--- | :--- | :---: | :---: | :--- |
| **Tier 0** | **Content-Addressed Proof Cache** (L1 VC + L2 Fragment) | `< 1 ms` (local) / `< 15 ms` (CAS) | 95%–99.9% on incremental commits | Retrieved `GFC1 v2` $\to$ Wall 2 re-check |
| **Tier 1** | **In-Process Core Solver** (`QF_IDL` + Intervals + EUF + ADT + Capped CDCL(T)) | `< 5 ms` | 65%–80% of cold VCs | Native `GFC1 v2` emission |
| **Tier 2** | **Persistent SMT/CHC Pool** (`Z3`, `cvc5`, `Spacer` with L3 Warm-Start) | `5 ms – 500 ms` | 15%–25% of cold VCs | `Alethe -> GFC1 v2` + L3 CHC lemmas |
| **Tier 3A** | **Nonlinear Portfolio** (`PolyCone` SDP-Rationalizer, `dReal` B&B, `MetiTarski`) | `50 ms – 5 s` | 2%–8% (DeFi/pricing/control) | `0x0A` / `0x0B` / `0x06` `GFC1 v2` |
| **Tier 3B** | **AI CEGIS v2 Synthesizer** (Neural Invariant/Lemma + `MARCO` MUS Loop) | `100 ms – 10 s` | Hard loops / deep induction | Synthesized hint $\to$ Tier 1/2/3A $\to$ `GFC1 v2` |

If all enabled tiers exhaust their resource budgets without a Wall 2 `Accept`, Wall 1 runs **`MARCO` MUS/MCS extraction** and counterexample minimization to emit a structured diagnostic (`E-VER-TIMEOUT` or `E-VER-COUNTEREXAMPLE`) — never silently downgrading to `Trusted` or `Proven`.

---

## 2. Pillar 1: Neural-Guided Proof & Invariant Synthesis (AI CEGIS v2)

### 2.1 Motivation & Scope Boundary

SMT solvers (`Z3`, `cvc5`) excel at decidable ground theories (`QF_LIA`, `EUF`, `ADT`, `BoundedMap`), but struggle with three creative synthesis bottlenecks in real-world Gift programs:
1. **Inductive Loop Invariants:** Strengthening a postcondition $Q$ into an inductive invariant $I$ across `while`/`for` loops and recursive `BoundedFold` traversals.
2. **Lexicographic Termination Ranks:** Synthesizing well-founded `decreases` tuples $(r_1, \dots, r_d) \in \mathbb{N}^d$ for mutually recursive or state-machine loops.
3. **Auxiliary Lemma Cuts & Quantifier Instantiations:** Proposing intermediate algebraic identities or `BoundedMap` cardinality lemmas that break exponential proof search in Tier 2/3A.

AI CEGIS v2 treats neural synthesis strictly as an **untrusted proposal generator** inside a classic Counterexample-Guided Inductive Synthesis (CEGIS) loop, anchored at the bottom by Wall 2 `GFC1 v2` verification.

### 2.2 Specialized Model Architecture & Deployment Constraints

To avoid cloud latency, privacy leakage of proprietary financial/aerospace codebases, and non-reproducible CI builds, AI CEGIS v2 specifies a **small, local, specialized architecture** rather than a general-purpose frontier cloud LLM:

- **Model Class:** Dual-profile specialized architectures (swappable behind the Class B `SynthesisOracle` contract):
  - **Profile S (Local CPU/NPU Default — 50M–150M parameters):** Looped-core encoder-decoder transformer (or Graph-Attention + Transformer hybrid) operating directly on tokenized, span-erased `M0-ANF` DAGs rather than raw surface syntax. Quantized to `INT4`/`INT8` (40–120 MB disk footprint), achieving `< 80 ms` per batch of $K=8$ candidates on a standard developer laptop CPU.
  - **Profile L (Optional On-Premise GPU CI Server — 1B–3B parameters):** Higher-capacity synthesis model for nightly deep-verification runs on complex cryptographic/control modules, still strictly behind the identical Wall 2 firewall.
- **Zero-Exfiltration Guarantee:** Local execution by default; zero source code, `M0-ANF`, or `MARCO` counterexamples leave the developer machine or private CI runner unless explicitly opted into an organization's self-hosted endpoint.
- **Deterministic Replay Mode:** In CI, `--ai-prover=replay-only` disables neural inference entirely and replays previously synthesized invariants/lemma hints recorded as untrusted proof-hint sidecars (`.gift_hints`), which are still re-verified into fresh `GFC1 v2` certificates by Wall 2. When inference is enabled (`--ai-prover=local-deterministic`), fixed-seed greedy/beam decoding with deterministic FP-invariant quantization kernels ensures bit-identical candidate sets across runs on the same hardware class.

### 2.3 Zero-Circular-Trust Training Data Flywheel

A classic failure mode in neural theorem proving is **model collapse / circular self-training** on unverified outputs. AI CEGIS v2 prevents this structurally via a strict Wall 2 admission gate:

```
  [Wall 1 Solver Runs] ──► [Wall 2 gift-verifier]
                                 │
              ┌──────────────────┴──────────────────┐
              ▼ (Accept: Proven)                    ▼ (Reject / CTI / Timeout)
   ┌─────────────────────────┐          ┌──────────────────────────────────┐
   │ Positive Training Tuple │          │ Negative / Contrastive Tuple     │
   │ • Canon M0-ANF Slice    │          │ • Canon M0-ANF Slice             │
   │ • Pruned GFC1 v2 Trace  │          │ • Rejected Candidate Invariant   │
   │ • Minimal Used Premises │          │ • MARCO MUS Core (Minimal Unsat) │
   │ • Proven Invariant/Rank │          │ • Concrete CTI Valuation sigma   │
   └────────────┬────────────┘          └────────────────┬─────────────────┘
                │                                        │
                └──────────────────►┌────────────────────┘
                                    ▼
                     [Offline Curated Corpus & DPO]
                     (Zero Unverified Positive Labels)
```

1. **Positive Corpus Extraction (Trace Distillation):** From every Wall 2-accepted `GFC1 v2` certificate, the offline trace extractor computes the **backward reachable cone** from the terminal `QED` node ($|V_P|-1$), pruning dead proof steps to recover the exact minimal premise set, active `InductionStep` invariants, `Farkas` linear combinations, and `PolyCone` multipliers.
2. **Negative & Hard-Example Corpus (`MARCO` MUS + CTI):** Whenever a candidate invariant $I_{\text{cand}}$ fails Base Case, Consecution, or Safety, Wall 1 extracts:
   - The concrete **Counterexample-to-Induction (CTI)** valuation $\sigma_{\text{CTI}}$ (showing exact variable values where $I_{\text{cand}}$ breaks);
   - The **`MARCO` Minimal Unsatisfiable Subset (MUS)** explaining which specific clauses conflict when attempting to close the proof.
3. **Training Objective:** Supervised fine-tuning on Wall 2-verified `(M0-ANF, spec) -> (Invariant / Rank / Lemma)` pairs, followed by Direct Preference Optimization (DPO) contrasting Wall 2-`Accept` candidates against near-miss `MARCO`/CTI-refuted candidates.

### 2.4 Formal AI CEGIS v2 Synthesis State Machine

Let a loop or recursive obligation be defined by $(\text{Pre}, B, T, \text{Post})$ where $\text{Pre}$ is entry condition, $B$ is loop guard, $T(\mathbf{x}, \mathbf{x}')$ is the `M0-ANF` transition relation, and $\text{Post}$ is the target postcondition.

**Algorithmic Protocol (Bounded CEGIS v2 Loop):**
1. **Round $r = 0$ (Context Packaging):** Extract the span-erased `M0-ANF` slice, variable sorts $\mathcal{S}$, active `GFI1 v2` callee postconditions, and any Tier 1/2 partial invariants into a canonical token sequence $C_0$ (capped at $L_{\max} = 4096$ tokens).
2. **Candidate Generation:** Query $\mathcal{O}_{\text{AI}}(C_r)$ via constrained grammar-guided decoding (enforcing valid Gift `spec` AST syntax and strictly typed variable references in scope — zero syntax/type hallucination) to emit top-$K$ ($K \le 8$) candidates $\{I^{(1)}, \dots, I^{(K)}\}$.
3. **Parallel Symbolic Triage (Wall 1):** For each candidate $I^{(j)}$ in parallel (within a `250 ms` per-candidate cap):
   - Check **Initiation (Base):** $\text{Pre}(\mathbf{x}) \implies I^{(j)}(\mathbf{x})$
   - Check **Consecution (Inductive Step):** $I^{(j)}(\mathbf{x}) \land B(\mathbf{x}) \land T(\mathbf{x}, \mathbf{x}') \implies I^{(j)}(\mathbf{x}')$
   - Check **Safety (Implication):** $I^{(j)}(\mathbf{x}) \land \neg B(\mathbf{x}) \implies \text{Post}(\mathbf{x})$
4. **Feedback & Refinement ($r < R_{\max} = 4$):**
   - If all three obligations are UNSAT (proven) for some $I^{(j)}$, proceed immediately to Step 5.
   - Otherwise, classify each candidate failure into one of three structured feedback classes:
     - *Too Strong* (Initiation fails): attach concrete entry counterexample $\sigma_{\text{init}} \models \text{Pre} \land \neg I^{(j)}$.
     - *Not Inductive* (Consecution fails): attach transition CTI pair $(\sigma, \sigma') \models I^{(j)}(\sigma) \land B(\sigma) \land T(\sigma, \sigma') \land \neg I^{(j)}(\sigma')$.
     - *Too Weak* (Safety fails): attach exit counterexample $\sigma_{\text{exit}} \models I^{(j)} \land \neg B \land \neg \text{Post}$ plus `MARCO` MUS of the missing postcondition clause.
   - Append the minimal structured feedback delta to $C_{r+1}$ and repeat.
5. **Mandatory `GFC1 v2` Compilation & Wall 2 Verification:**
   - The winning candidate $I^*$ is injected as an internal `InductionStep` cut, and Wall 1 compiles all three sub-proofs (Initiation, Consecution, Safety) into a single flat topological `GFC1 v2` certificate $\mathrm{cert}$.
   - $\mathrm{cert}$ is submitted to `Wall2.verify(VC, cert)`.
   - **Hard Rejection Rule:** If Wall 2 returns `Reject` for any reason (e.g., solver translation bug, missing premise, arithmetic overflow), $I^*$ is **unconditionally discarded** (never accepted, never cached in L1/L2, never added to the positive training corpus), and diagnostic `W-VER-AI-HINT-REJECTED` is logged to telemetry.

### 2.5 Grammar-Constrained Decoding & Proof-Hint Channels

Beyond loop invariants, AI CEGIS v2 supports three strictly typed hint channels—all untrusted:
1. **Invariant Hints (`INV_HINT`):** Boolean `M0-ANF` predicates over in-scope loop variables.
2. **Ranking Hints (`RANK_HINT`):** Tuples of integer/non-negative expressions $(e_1, \dots, e_d)$ verified against well-founded `<` on $\mathbb{N}^d$.
3. **Lemma / Trigger Hints (`LEMMA_HINT`):** Intermediate ground equalities, inequalities, or `BoundedMap` key-instantiation terms that Wall 1 attempts to prove first as `GFC1 v2` sub-lemmas before resuming the main VC proof.

---

## 3. Pillar 2: Incremental Cross-Commit CHC / Spacer & Proof Caching

### 3.1 Target Performance SLA

In a 1M-LOC Gift monorepo (~25,000 Zone A functions across ~400 modules), cold full-repo verification may take several minutes across CI workers. On a typical developer edit modifying **1 function body** (with unchanged `GFI1 v2` public `spec` interface), Pillar 2 targets:
- **Dependency & Cache Key Computation:** `< 20 ms`
- **Untouched Functions (24,999 functions):** `0 ms` solver time; **L1 Cache Hit** + Wall 2 re-check skipped only when the module's signed `GFC1 v2` + `gift.lock v2` Merkle root is unchanged, OR `< 250 ms` parallel Wall 2 re-verification under `--verify-cache-strict`.
- **Edited Function (1 function):** `< 150 ms` via L2 Proof-Fragment Reuse + L3 Spacer Frame Warm-Start.
- **Total Incremental Developer Turnaround (p95):** **`< 500 ms`**.

### 3.2 Canonical Keying & Strict Hash Partition Compliance

Per `Doc 95` §5.1 (Universe Closure #1 Unified Hash Registry):
- **Wall 2 TCB** continues to use **`SHA-256` ONLY** (`ast_fn_sha256`, `vc_sha256`, `H_cert`).
- **Track B5 Caching Layer** sits strictly outside Wall 2 and uses **`BLAKE3` ONLY** with injective length-prefixed framing $\mathcal{E}(\dots)$ and NUL-terminated domain tags conforming to `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`:

| Cache Tier | Domain Tag (NUL-terminated) | Hash | Preimage Tuple $\mathcal{E}(\dots)$ | Cached Value |
| :--- | :--- | :---: | :--- | :--- |
| **L1 VC Cache** | `"GIFT:CACHE:VC_KEY:V1\0"` | `BLAKE3` | `(canon_ver, gfc1_ver, H_fn_sha256, H_vc_sha256, sorted_callee_gfi_sha256s)` | Complete `GFC1 v2` binary blob + `H_cert` |
| **L2 Fragment Cache** | `"GIFT:CACHE:FRAG_KEY:V1\0"` | `BLAKE3` | `(canon_ver, gfc1_ver, canon_sub_vc_cnf, local_sort_table)` | Relocatable `GFC1 v2` sub-DAG (normalized term/step IDs) |
| **L3 CHC / Spacer Cache** | `"GIFT:CACHE:CHC_POB:V1\0"` | `BLAKE3` | `(canon_ver, chc_pred_sig_hash, rel_body_digest, caller_env_hash)` | Learned Spacer inductive frame lemmas $F_k$ & POB summaries |

#### Span-Erased Canonicalization Invariant
Before hashing `M0-ANF` VCs for `L1` and `L2`, the canonicalizer deterministically strips:
- Source file paths, line/column `ByteSpan` offsets, comments, and whitespace;
- Alpha-renamable local SSA variable names (replaced by canonical De Bruijn / DFS-order indices `%0, %1, ...`);
- Non-semantic declaration ordering of independent pure helper clauses (lexicographically sorted).

**Consequence:** Reformatting a file, adding documentation comments, renaming a local variable, or editing an unrelated function in the same file yields the **exact same `BLAKE3` `L1` key** (`100%` cache hit).

### 3.3 Modular Invalidation via the `GFI1 v2` Interface Firewall

Gift's modular assume-guarantee verification (`GFI1 v2`) provides an exact invalidation boundary across commits:

1. **Case A — Internal Body Edit (Unchanged `GFI1 v2` `spec`):**
   - Function $f$'s body changes, but its `GFI1 v2` interface digest $H_{\text{gfi}}(f)$ (signature + `requires`/`ensures`/`conserves`/effect row) is identical.
   - **Invalidation Blast Radius:** **Only $f$ itself** ($1$ VC). Zero callers of $f$ are invalidated because every caller's VC depends solely on $H_{\text{gfi}}(f)$, never on $f$'s implementation body.
2. **Case B — `GFI1 v2` `spec` Edit (Strengthened or Weakened Contract):**
   - $H_{\text{gfi}}(f)$ changes.
   - **Invalidation Blast Radius:** $f$ plus the exact set of direct callers $\{g \mid f \in \mathsf{Calls}(g)\}$ from the workspace reverse-dependency index. Transitive callers $h$ of $g$ remain cached unless $g$'s own `GFI1 v2` also changes.
3. **Case C — Local Control-Flow Edit Inside a Large Function (L2 Fragment Reuse):**
   - When $f$ has $N$ verification paths (e.g., a 12-arm `match` state transition) and only 1 arm changes, Wall 1 decomposes $\mathrm{VC}(f)$ into independent path-condition sub-obligations $\mathrm{VC}_1, \dots, \mathrm{VC}_N$.
   - The 11 unchanged arms hit **L2 Fragment Cache** in `< 1 ms`. Wall 1 solves only the 1 modified arm, then performs a single $O(|V|+|E|)$ **Topological DAG Stitch & Hash-Cons Pass** combining all 12 sub-DAGs into one valid `GFC1 v2` certificate for $f$.

### 3.4 Cross-Commit CHC / Spacer Incremental Warm-Starting (L3)

For Constrained Horn Clause (CHC) verification of inter-procedural invariants and complex state machines (e.g., `Spacer` / PDR / IC3), cold discovery of inductive frames $F_0, F_1, \dots, F_\infty$ dominates solve time. Track B5 introduces **Cross-Commit Spacer Frame Persistence**:

1. **Snapshot Export on Success:** When `Spacer` converges on an inductive interpretation $M(P) = \bigwedge_i \phi_i$ for predicate $P$, Wall 1 serializes the minimal invariant lemmas $\{\phi_i\}$ (pruned of subsumed clauses) into the L3 cache keyed by `K_chc` (and indexed by `pred_symbol_id` for cross-commit fuzzy lookup when a commit modifies a single transition rule).
2. **Warm-Start Seeding on Next Commit:** When a commit edits a function's transition relation $T \to T'$:
   - Wall 1 fetches the previous commit's invariant lemma set $\{\phi_i\}$ from L3.
   - Instead of blindly trusting $\{\phi_i\}$, Wall 1 runs a **fast parallel inductiveness filter** ($\approx 2\text{ ms}$ per lemma in Tier 1/2):
     - Lemmas that remain inductive under $T'$ are immediately injected as **seed clauses into Spacer's $F_\infty$ / initial frame**;
     - Lemmas broken by $T'$ are dropped (or passed as weakened seed templates to AI CEGIS v2).
3. **Certificate Compilation:** Once Spacer converges (typically in 1–2 PDR iterations instead of 50+), the resulting inductive invariant is compiled into a standard `GFC1 v2` `InductionStep` certificate and verified by Wall 2.

### 3.5 Zero-Trust Cache Security & Anti-Poisoning Protocol

Both the local cache (`.gift_cache/proofs_v2.gfcas`, memory-mapped LMDB/CAS) and shared remote CI cache (`GFCAS2` object store) are **strictly untrusted** (Threat Model §6.3):

1. **Mandatory Wall 2 Re-Verification on Every Untrusted Fetch:**
   - Every `GFC1 v2` blob fetched from a remote CI cache (`GFCAS2`) **MUST** pass `Wall2.verify(VC, cert) == Accept` locally before being accepted into the build or committed to `gift.lock v2`. Because Wall 2 runs in $O(|V|+|E|)$ linear time (`< 1 ms` per typical function), re-checking 1,000 fetched certificates across 8 cores takes `< 150 ms`.
2. **Exact Header Binding Check:** Wall 2 independently recomputes `SHA-256` $H_{\text{fn}}$ and $H_{\text{vc}}$ from the local `M0-ANF` and rejects any cached certificate whose header fields `ast_fn_sha256` or `vc_sha256` do not match bit-for-bit.
3. **Automatic Quarantine on Poisoning:** If a cache hit fails Wall 2 verification, Wall 1 emits `W-VER-CACHE-CORRUPT`, deletes/quarantines the poisoned entry, and transparently falls back to cold Wall 1 proving. A poisoned cache can **at worst** cause a cache miss (latency degradation), **never** a false `Proven` badge.

---

## 4. Pillar 3: Non-Linear Polynomial & Transcendental Verification

### 4.1 Target Domains & The Zero-Floating-Point Wall 2 Rule

High-assurance Gift v1.5/v2.0 applications routinely require nonlinear arithmetic (`QF_NIA`, `QF_NRA`, and bounded transcendental inequalities):
- **DeFi & Financial Pricing:** Constant-product AMMs ($x \cdot y \ge k$), StableSwap invariants ($A n^n \sum x_i + D = A D n^n + \frac{D^{n+1}}{n^n \prod x_i}$), Uniswap v3 concentrated liquidity ($\sqrt{P}$ tick bounds), bond convexity, and Black-Scholes / Greeks risk envelopes.
- **Physical & Cyber-Physical Control:** Quadratic Lyapunov stability ($V(x) = x^T P x > 0$, $\dot{V}(x) \le -\alpha V(x)$), drone/robotics collision-avoidance barriers (Control Barrier Functions), and PID saturation bounds.

**Constitutional Rule (Zero Floating-Point Trust in Wall 2):**  
IEEE-754 floating-point rounding bugs in numerical SDP solvers or interval libraries can silently invalidate a nonlinear proof. Therefore, **Wall 2 NEVER executes floating-point arithmetic.** All Track B5 nonlinear solvers execute in Wall 1 and must **project, rationalize, or subdivide** their numerical findings into exact certificates using only Wall 2's already-frozen opcodes (`Doc 95` §2.1):
- **`0x0A PolyCone`**: Exact `BigInt` Positivstellensatz / Sum-of-Squares (SOS) cone identity in $\mathbb{Z}[\mathbf{x}]$.
- **`0x0B IntervalCert`**: Exact `BigRat` ($p/q$, $q > 0$, $\gcd(|p|,q)=1$) interval enclosure with zero floating-point rounding and strict $0 \notin [c,d]$ division guard.
- **`0x06 Farkas`** (`I256` linear conflict), **`0x08 EuclidScale`** (decimal/Euclidean quantization), **`0x09 NonNegMul`** ($a \ge 0 \land b \ge 0 \implies a\cdot b \ge 0$), and **`0x02 Rup`** (case-split closure).

### 4.2 Pipeline A: SOS / `PolyCone` Exact Rationalization (SDP $\to$ `0x0A PolyCone`)

To prove that a polynomial inequality system $\{g_1(\mathbf{x}) \ge 0, \dots, g_k(\mathbf{x}) \ge 0\}$ is unsatisfiable (equivalently, that a target polynomial inequality holds on a semialgebraic region), Wall 1 searches for a **Positivstellensatz / Stengle certificate**:

$$\sum_{i=1}^{m} s_i(\mathbf{x}) \cdot \prod_{j \in S_i} g_j(\mathbf{x}) \;+\; c_0 \;=\; 0 \qquad (c_0 \in \mathbb{Z}_{>0},\; s_i \in \Sigma[\mathbf{x}])$$

where each $s_i(\mathbf{x}) = \sum_\ell q_{i,\ell}(\mathbf{x})^2$ is an exact Sum-of-Squares polynomial.

#### Four-Stage Untrusted-to-Exact Rationalization Pipeline

1. **Stage 1 — Degree-Bounded SDP Relaxation (Numerical, Wall 1):**
   - Select monomial basis $\mathbf{m}(\mathbf{x})$ up to half-degree $d/2$ (starting at $d = 2$, escalating up to $d_{\max} = 6$ within budget; Newton-polytope pruning eliminates irrelevant monomials).
   - Solve the resulting Semidefinite Program (SDP) via an interior-point solver (e.g., Clarabel / CSDP / Mosek-compatible backend) to obtain approximate Gram matrices $Q_i^{\text{fp}} \succeq 0$.
2. **Stage 2 — Facial Reduction (Handling Strictly Singular Boundary Solutions):**
   - If $Q_i^{\text{fp}}$ has near-zero eigenvalues ($\lambda_{\min} < 10^{-8}$), rounding directly may push an eigenvalue negative. Wall 1 performs **facial reduction** to project the SDP onto a lower-dimensional face where $Q_i^{\text{fp}} \succ 0$ is strictly positive definite.
3. **Stage 3 — Peyrl-Parrilo Rational Projection & Exact $LDL^T$ Verification:**
   - Round $Q_i^{\text{fp}}$ to nearby rationals $\tilde{Q}_i \in \mathbb{Q}^{r \times r}$ with bounded denominator $D \le 2^{48}$.
   - Orthogonally project $\tilde{Q}_i$ onto the exact affine linear subspace defined by the polynomial coefficient-matching equations (guarantees **exact zero monomial residual**, preventing `E-VER-TCB-POLYCONE-RESIDUAL`).
   - Run an **exact rational $LDL^T$ factorization** (zero floating-point) to verify $Q_i^{\mathbb{Q}} = L_i D_i L_i^T$ with every diagonal entry $d_{i,r} \ge 0$ in $\mathbb{Q}$.
4. **Stage 4 — Denominator Clearing & `0x0A PolyCone` Emission:**
   - Multiply through by the positive integer $\Lambda = \operatorname{lcm}(\text{all denominators})$ so every polynomial $q_{i,\ell}(\mathbf{x}) \in \mathbb{Z}[\mathbf{x}]$ and constant $c_0 \in \mathbb{Z}_{>0}$ are exact `BigInt` values.
   - Emit a single `0x0A PolyCone` node. Wall 2 checks the polynomial identity in $\mathbb{Z}[\mathbf{x}]$ in polynomial time ($O(N^2)$ worst case, `Doc 95` Theorem `W2`) with zero residual tolerance.

### 4.3 Pipeline B: Adaptive Interval Subdivision (`dReal` $\to$ `0x0B IntervalCert` + `0x02 Rup`)

Many nonlinear inequalities (rational functions, division-heavy pricing curves, high-degree non-SOS expressions) are better discharged by **Interval Constraint Propagation (ICP) and Branch-and-Bound** (e.g., `dReal`-style $\delta$-unsat refutation):

1. **Global Box Check:** Given compact variable bounds $\mathbf{x} \in B_0 = \prod_{j=1}^m [L_j, U_j]$ ($L_j, U_j \in \mathbb{Q}$), Wall 1 first tests whether a single exact `BigRat` interval evaluation $\mathcal{I}_{\mathbb{Q}}(e, B_0)$ refutes the negated VC.
2. **Adaptive Bisection on Dependency Over-Approximation:** If $\mathcal{I}_{\mathbb{Q}}(e, B_0)$ straddles zero (due to the interval dependency problem, e.g., $x - x^2$ on $[0, 1]$), Wall 1 splits the variable $x_j$ with highest smear/width sensitivity at a dyadic rational midpoint $m_j = (L_j + U_j)/2$ into two sub-boxes $B_{\text{left}}$ ($x_j \le m_j$) and $B_{\text{right}}$ ($x_j \ge m_j$).
3. **Tree-to-DAG Lowering into Frozen `GFC1 v2`:**
   - Once every leaf box $B_k$ ($k = 1 \dots M$) is refuted by exact `BigRat` interval arithmetic (with strict $0 \notin [c, d]$ for every denominator), Wall 1 emits:
     - For each leaf $B_k$: one **`0x0B IntervalCert`** node deriving the contradiction $\neg(B_k \land \neg\mathrm{VC})$.
     - For each internal bisection split at $m_j$: one **`0x06 Farkas`** tautology clause $[(x_j \le m_j) \lor (x_j \ge m_j)]$ combined with **`0x02 Rup`** binary resolution collapsing the two child refutations into the parent box refutation.
   - **Certificate Size Budget:** Bisection is strictly capped at $M_{\max} = 4,096$ leaf boxes (default) so the emitted `GFC1 v2` certificate stays compact (`< 2 MB`) and Wall 2 verifies it in `< 20 ms`.

### 4.4 Pipeline C: Transcendental Functions (`MetiTarski` $\to$ Certified Rational Envelopes)

Transcendental functions ($\exp, \ln, \sin, \cos, \arctan, \sqrt{\cdot}$) are ubiquitous in financial pricing (`exp(-r*T)`), continuous-time control, and signal processing. Wall 2 does **not** add transcendental opcodes (`+0 LOC TCB`). Instead, Track B5 uses **Certified Piecewise Rational Envelopes** (`MetiTarski` + Taylor/Padé remainder bounds):

1. **Zone A Specification Contract (`std.math.exact`):** Every transcendental primitive exposed to Zone A `spec` clauses is axiomatized over compact intervals $[a, b] \subset \mathbb{Q}$ via a **library of Lean-4-mechanized rational envelope inequalities** (stored as verified `GFI1 v2` axioms in `std.math.exact`):
   $$P_{\text{lo}}^{(d)}(x) \;\le\; f(x) \;\le\; P_{\text{hi}}^{(d)}(x) \qquad \forall x \in [a, b]$$
   where $P_{\text{lo}}^{(d)}, P_{\text{hi}}^{(d)} \in \mathbb{Q}(x)$ are Padé or Taylor polynomials with Lagrange remainder rigorously absorbed into the rational endpoints (e.g., for $\exp(x)$ on $[-1, 1]$, degree-7 Padé achieves $< 10^{-11}$ enclosure width).
2. **Wall 1 `MetiTarski` Reduction:** Given a VC containing transcendental calls, Wall 1's `MetiTarski`-inspired backend selects the minimal envelope degree $d \in \{3, 5, 7, 11\}$ and range-reduction shift (e.g., $\exp(x) = 2^k \exp(x - k\ln 2)$ with rational $\ln 2$ enclosure), substituting each transcendental term with its rational upper/lower envelope.
3. **Wall 2 Discharge:** The resulting purely rational/polynomial obligation is discharged by Pipeline A (`0x0A PolyCone`) or Pipeline B (`0x0B IntervalCert`) + `0x06 Farkas` + `0x01 Input` (importing the `std.math.exact` envelope premise).

#### Explicit Honest Boundary Disclosure (Constitutional Law 11)
Consistent with Gift's Honest Boundary Manifesto:
- General `QF_NIA` (Hilbert's Tenth Problem) and unbounded real arithmetic with $\sin/\cos$ (Richardson's Theorem) are **mathematically undecidable**.
- Track B5 **never** claims completeness on arbitrary nonlinear/transcendental formulas. When degree $d_{\max}$ or bisection budget $M_{\max}$ is exceeded, Wall 1 returns an honest `E-VER-NONLINEAR-BUDGET` diagnostic with the narrowest unrefuted sub-box $B_{\text{ambig}}$ (helping the developer either tighten a domain precondition or spot a real edge-case violation).

### 4.5 Worked Mathematical Design Traces (Zero Code)

#### Trace 1: AMM Constant-Product Swap Invariant ($x' \cdot y' \ge x \cdot y$)
- **Obligation:** Given reserves $x, y \in \mathbb{Z}_{>0}$, input $\Delta x \in \mathbb{Z}_{>0}$, fee $30\,\text{bps}$ ($\Delta x_{\text{eff}} = \lfloor 997 \cdot \Delta x / 1000 \rfloor$), and output $\Delta y = \lfloor (y \cdot \Delta x_{\text{eff}}) / (x + \Delta x_{\text{eff}}) \rfloor$, prove $(x + \Delta x)(y - \Delta y) \ge x \cdot y$.
- **Wall 1 Discharge:**
  1. `0x08 EuclidScale` emits exact floor-division inequalities: $1000 \Delta x_{\text{eff}} \le 997 \Delta x$ and $(x + \Delta x_{\text{eff}})\Delta y \le y \cdot \Delta x_{\text{eff}}$.
  2. `0x09 NonNegMul` derives $x + \Delta x \ge x + \Delta x_{\text{eff}} > 0$.
  3. `0x0A PolyCone` combines the linear/bilinear inequalities with exact `BigInt` positive multipliers to derive $-(x + \Delta x)(y - \Delta y) + x \cdot y \le 0$ with zero monomial residual.
  4. Wall 2 checks the 7-node DAG in `< 0.2 ms`.

#### Trace 2: Quadratic Lyapunov Control Stability ($\dot{V}(x) \le -\alpha V(x)$)
- **Obligation:** For a 2D state vector $(x_1, x_2) \in [-10, 10]^2$ with saturation nonlinearity $\text{sat}(u)$ and $V(x) = 3x_1^2 + 2x_1 x_2 + 5x_2^2$, prove $\dot{V}(x) \le -\frac{1}{10} V(x)$ outside the deadband $\|x\|_\infty \ge \frac{1}{100}$.
- **Wall 1 Discharge:**
  1. Piecewise linear saturation splits into 3 regions via `0x02 Rup` + `0x06 Farkas`.
  2. Linear region discharges in a single `0x0A PolyCone` quadratic SOS certificate ($Q \in \mathbb{Z}^{2 \times 2}$ exact `LDL^T`).
  3. Saturated boundary regions discharge via 24-box `dReal` subdivision lowered to `0x0B IntervalCert` leaves + `0x02 Rup` resolution closure.

---

## 5. Pillar 4: Automated `GFC1 v2 -> Lean 4` Proof-Term Exporter

### 5.1 Motivation: Independent Third-Party Auditability

In regulated industries—central-bank settlement ledgers, aerospace flight software (DO-178C / DO-333), medical devices (IEC 62304), and automotive safety (ISO 26262)—external auditors often require verification by an **independent, community-audited proof assistant** so that even a hypothetical bug in Gift's Rust Wall 2 implementation or LLVM/rustc toolchain cannot escape detection.

Pillar 4 provides an offline, untrusted transpiler (`gift export-lean`) that translates any Wall 2-accepted `(M0-ANF, VC, GFC1 v2)` triple into a **standalone, self-contained Lean 4 proof term** checked by Lean 4's independent Calculus of Inductive Constructions (CIC) kernel.

### 5.2 Export Architecture & `GiftKernel.lean` Foundation

```
  Verified (M0-ANF, VC, GFC1 v2) ──► [gift export-lean (Untrusted Transpiler)]
                                                    │
                    ┌───────────────────────────────┴───────────────────────────────┐
                    ▼                                                               ▼
      [GFAUDIT1 Audit Bundle]                                         [Standard Lean 4 CIC Kernel]
      • GiftKernel.lean (Audited, Axiom-Free Semantics)               • Independently type-checks
      • Exported_<fn_hash>.lean (Generated Proof Term)                  Exported_<fn_hash>.lean
      • manifest.json (SHA-256 Binding to gift.lock v2)               • Runs #print axioms check
      • lean-toolchain (Pinned Lean 4 Release Hash)                   • Verdict: PASS (Zero sorryAx)
```

1. **Audited `GiftKernel.lean` Prelude (Mechanized per `ADR-104` Phase M1):**
   - Defines Gift's exact `M0-ANF` sorts (`Int`, `I256`, `Rat`, `Decimal S`, `Option`, `BoundedMap`, `BoundedSet`, `BoundedVec`) and proves the soundness of every `GFC1 v2` rule (`0x01..0x19`) **from first principles** inside Lean 4 (zero custom axioms).
2. **DAG-Sharing Preservation (`O(|V_T| + |V_P|)` Output Size):**
   - Naive tree unfolding of a `GFC1 v2` DAG would cause exponential blowup in Lean 4 term size.
   - Instead, `gift export-lean` emits:
     - Term DAG $G_T$ as a flat sequence of `let t_k := ...` bindings in exact topological order $k = 0 \dots |V_T|-1$.
     - Proof DAG $G_P$ as a flat sequence of `have h_i : P_i := ...` proof steps in exact topological order $i = 0 \dots |V_P|-1$, referencing prior `h_j` ($j < i$) by identifier.
   - Because Lean 4's kernel preserves `let`/`have` sharing, exported `.lean` file size and kernel checking time remain **linear** in $|V_T| + |V_P|$.

### 5.3 Complete `GFC1 v2` Opcode $\longrightarrow$ Lean 4 Proof-Term Translation Table

Every enabled opcode in `Doc 95` §2.1 maps deterministically to a verified Lean 4 proof term backed by `GiftKernel.lean`:

| Wire Byte | `GFC1 v2` Opcode | Lean 4 Proof-Term Lowering | Checking Strategy in Lean 4 CIC |
| :---: | :--- | :--- | :--- |
| `0x01` | `Input` | Direct binder reference `h_vc_k` from negated-VC hypotheses | $O(1)$ variable lookup |
| `0x02` | `Rup` | `GiftKernel.rup_step` (or explicit binary resolution chain `Or.elim`) | Reflective clause-unit check / direct term |
| `0x03` | `EqChain` | Tagged composition of `Eq.refl`, `Eq.symm`, `Eq.trans`, `congrArg` | Native CIC equality kernel |
| `0x04` | `AdtInj` | Constructor projection lemma (`GiftKernel.adt_inj_ctor_r`) | Inductive recursor elimination |
| `0x05` | `AdtDisj` | Constructor disjointness lemma (`noConfusion` / `GiftKernel.adt_disj`) | Inductive `noConfusion` kernel |
| `0x06` | `Farkas` | `GiftKernel.farkas_unsat` applied to exact `Int` coefficient vector | **Proof by Reflection** (proven sound in `GiftKernel.lean`) |
| `0x07` | `SliceLen` | `GiftKernel.slice_len_nonneg` | Proven ground lemma |
| `0x08` | `EuclidScale` | `GiftKernel.euclid_scale_bound` (`Int.ediv`/`Decimal<S>`) | Proven ground lemma |
| `0x09` | `NonNegMul` | `Int.mul_nonneg` | Proven ground lemma |
| `0x0A` | `PolyCone` | `GiftKernel.polycone_unsat` on canonical Horner-form `Int` polynomials | **Proof by Reflection** (exact polynomial ring normalizer, proven sound) |
| `0x0B` | `IntervalCert` | `GiftKernel.interval_enclose` on exact `Rat` interval evaluator | **Proof by Reflection** (exact `Rat` interval arithmetic, proven sound) |
| `0x10` | `OptExhaust` | `Option.casesOn` exhaustiveness lemma | Inductive cases |
| `0x11` | `CollBounds` | `GiftKernel.coll_bounds` ($0 \le \text{len} \le N$) | Proven ground lemma |
| `0x12..0x15` | `MapEmpty`, `MapRoW`, `MapDel`, `MapDelta` | `GiftKernel.bmap_*` McCarthy array & cardinality lemmas | Proven `BoundedMap` theory |
| `0x16..0x18` | `SetAx`, `VecPushPop`, `VecSet` | `GiftKernel.bset_*` / `GiftKernel.bvec_*` lemmas | Proven `BoundedSet`/`BoundedVec` theory |
| `0x19` | `SlabUndoInv` | `GiftKernel.frame_disjoint_undo` | Proven separation/frame lemma |
| — | `InductionStep` | `Nat.strongRecOn` / `WellFounded.fix` over explicit measure | Structural / WF recursion in CIC |
| — | `QED` | `False.elim h_last` closing the negated-VC contradiction | Native CIC `False` elimination |
| `0xFF` | `DevHole` | **Unconditional Export Refusal** (`E-EXP-DEVHOLE-FORBIDDEN`) | Never emits `sorry` |

### 5.4 Reflective Verification Without `native_decide` Trust Expansion

A critical subtlety in Lean 4 proof export is avoiding `Lean.ofReduceBool` / `native_decide`, which adds the Lean compiler itself to the TCB. Track B5 enforces a **strict kernel-reduction-only rule**:
- For `0x06 Farkas`, `0x0A PolyCone`, and `0x0B IntervalCert`, `GiftKernel.lean` provides **kernel-reducible** (`rfl`-computable) decision procedures over canonical binary `Int`/`Rat` representations, paired with formal soundness theorems (`farkas_checker_sound`, `polycone_checker_sound`, `interval_checker_sound`).
- Checking proceeds strictly inside Lean 4's pure CIC kernel reducer (`Decidable.decide` / `Eq.refl`), adding **zero** compiler trust.

### 5.5 Zero-Sorry & Axiom-Audit Certification (`GFAUDIT1` Bundle)

Every exported regulatory audit bundle (`GFAUDIT1` archive) MUST pass an automated 4-gate verification protocol on an air-gapped auditor machine:
1. **Cryptographic Source-to-Cert Binding:** Verify `manifest.json` `SHA-256` digests match `gift.lock v2`, `M0-ANF` AST (`H_fn`), VC (`H_vc`), and `GFC1 v2` binary (`H_cert`).
2. **Independent Lean 4 Type Check:** Run `lake build` with the pinned `lean-toolchain` version; exit code MUST be `0`.
3. **Strict Axiom Audit:** Evaluate `#print axioms <exported_theorem>` and assert the output set is a subset of `{propext, Quot.sound, Classical.choice}` (or strictly `{propext, Quot.sound}` for constructive VCs). Any occurrence of `sorryAx`, `Lean.ofReduceBool`, `Lean.trustCompiler`, or custom axioms fails the audit unconditionally (`E-EXP-AXIOM-VIOLATION`).
4. **Reproducible Re-Export Check:** Re-running `gift export-lean` on the bundled `GFC1 v2` produces byte-identical `.lean` output.

---

## 6. Diagnostics, Resource Budgets & Adversarial Threat Model

### 6.1 Track B5 Diagnostic Registry Extension (Non-Breaking Class B Namespace)

All Track B5 diagnostics adhere to `Doc 98`'s unified severity/phase taxonomy without modifying any frozen Class A error code:

| Code | Severity | Subsystem | Trigger Condition | Action / Recovery |
| :--- | :---: | :--- | :--- | :--- |
| `W-VER-AI-HINT-REJECTED` | `Warning` | AI CEGIS v2 | AI-synthesized invariant/lemma failed `GFC1 v2` compilation or Wall 2 check | Candidate discarded; logged to negative corpus; fallback to Tier 2/3 |
| `W-VER-AI-BUDGET-EXHAUSTED` | `Warning` | AI CEGIS v2 | Reached $R_{\max}=4$ CEGIS rounds or `10s` wall-clock cap | Emit `MARCO` MUS + CTI trace to user for manual `spec` hint |
| `W-VER-CACHE-CORRUPT` | `Warning` | Proof Cache | Cached `GFC1 v2` failed local Wall 2 verification or `SHA-256` mismatch | Quarantine cache entry; fall back to cold Wall 1 proving |
| `E-VER-NONLINEAR-BUDGET` | `Error` | Nonlinear (B5.3) | Exceeded $d_{\max}=6$ SOS degree or $M_{\max}=4096$ bisection boxes | Report narrowest unrefuted rational sub-box $B_{\text{ambig}}$ |
| `E-VER-TCB-POLYCONE-RESIDUAL` | `Error` | Wall 2 (Class A) | `0x0A PolyCone` monomial residual $\neq 0$ (e.g., failed SDP rounding) | Wall 2 fail-closed reject; Wall 1 retries with tighter facial reduction |
| `E-EXP-DEVHOLE-FORBIDDEN` | `Error` | Lean 4 Exporter | Attempted to export a `GFC1 v2` containing `0xFF DevHole` | Export aborted; zero `sorry` allowed |
| `E-EXP-AXIOM-VIOLATION` | `Error` | Lean 4 Exporter | `#print axioms` detected `sorryAx`, `ofReduceBool`, or unknown axiom | Audit bundle rejected |

### 6.2 Resource & Latency Budgets

| Subsystem | Hard Memory Cap | Default Wall-Clock Cap | Output Size Cap | Determinism Mode |
| :--- | :---: | :---: | :---: | :--- |
| **AI CEGIS v2 (Profile S)** | `512 MB` RSS | `10 s` / VC (`4` rounds) | `<= 8` candidates / round | Fixed-seed greedy/beam + `--ai-prover=replay-only` |
| **L1/L2/L3 Proof Cache** | `256 MB` mmap | `< 15 ms` remote fetch | `10 GB` local LRU cap | Content-addressed `BLAKE3`; Wall 2 re-checked |
| **Nonlinear (`PolyCone`/B&B)** | `1 GB` / worker | `5 s` / VC (`30 s` `--deep`) | `<= 4,096` boxes / `< 2 MB` cert | Deterministic rational rounding & bisection order |
| **Lean 4 Exporter** | `1 GB` | `30 s` / module export | Linear $O(|V_T|+|V_P|)$ | Byte-identical deterministic `.lean` emission |

### 6.3 Adversarial Threat Model & Defense Matrix

| Threat Vector | Attack Mechanism | Defense / Mitigation | Residual Soundness Risk |
| :--- | :--- | :--- | :---: |
| **Compromised / Poisoned AI Weights** | Supply-chain tampered local model weights propose subtle unsound invariants | Every AI proposal MUST compile to `GFC1 v2` and pass Wall 2 (`Theorem W1`) | **Zero** (liveness/DoS only, bounded by `10s` cap) |
| **Prompt Injection via Source Comments** | Attacker embeds adversarial text in comments to hijack AI synthesizer | AI CEGIS v2 consumes strictly **span-erased, comment-stripped `M0-ANF`** + grammar-constrained decoding | **Zero** |
| **Poisoned Remote CI Cache (`GFCAS2`)** | Attacker injects forged `GFC1 v2` or swaps proof for a weaker VC | Every cache fetch undergoes local Wall 2 `SHA-256` binding + linear proof check (`Theorem W3`) | **Zero** |
| **SDP Floating-Point Drift Forgery** | Numerical solver accepts $p(x) = \text{SOS} - 10^{-11}$ as "non-negative" | Wall 2 enforces exact `BigInt` zero-residual check on `0x0A PolyCone` (`E-VER-TCB-POLYCONE-RESIDUAL`) | **Zero** |
| **Certificate Zip-Bomb / Stack-Overflow DoS** | Adversarial Wall 1 emits deeply nested `GFC1 v2` DAG to crash Wall 2 | Wall 2 is strictly non-recursive, iterative $O(|V|+|E|)$ / $O(N^2)$ with $\le 16\,\text{KB}$ stack (`Theorem W2`) | **Zero** |
| **Lean 4 Audit Smuggling (`sorry` / `native_decide`)** | Buggy exporter hides unproven step behind `sorry` or compiler trust | Automated `#print axioms` gate + `E-EXP-DEVHOLE-FORBIDDEN` + air-gapped `lake build` | **Zero** (modulo Lean 4 CIC kernel soundness) |

---

## 7. Class B Swappability, Phased Roadmap (`v1.5` $\to$ `v2.0`) & Constitutional Compliance

### 7.1 Clean Swappable Boundary (Conceptual Interface Contracts)

Every Track B5 subsystem is isolated behind a narrow, versioned internal boundary inside `gift-verify` (Wall 1) so teams can swap models, cache stores, SDP solvers, or Lean 4 versions across `v1.x` / `v2.x` without touching Class A:
- **`ProofCacheBackend`:** `(K_vc: BLAKE3) -> Option<GFC1Bytes>` and `(K_chc: BLAKE3) -> Option<SpacerFrameSet>` (swappable across local LMDB, S3/GCS `GFCAS2`, or Bazel Remote Cache).
- **`SynthesisOracle`:** `(M0AnfSlice, CtiFeedback) -> Vec<TypedSpecCandidate>` (swappable across Profile S local CPU model, Profile L GPU server, or deterministic `replay-only` sidecar).
- **`NonlinearDischargeBackend`:** `(PolySystem | TranscendentalVC) -> Result<GFC1Fragment, AmbiguousBox>` (swappable across Clarabel/CSDP/dReal/MetiTarski portfolios).
- **`ExternalProofExporter`:** `(M0Anf, VC, GFC1v2) -> AuditBundle` (Lean 4 primary; architecture extends cleanly to Coq/Rocq or Isabelle/HOL in future Class B plugins).

### 7.2 Phased Delivery Roadmap (`v1.5` $\to$ `v2.0`)

| Release | Track B5 Milestones Delivered | Exit Gate Criteria |
| :--- | :--- | :--- |
| **`v1.5` (Near-Term)** | 1. **L1 VC + L2 Proof-Fragment Cache** (`BLAKE3` $\to$ `GFC1 v2` + local/remote `GFCAS2`)<br>2. **Automated `GFC1 v2 -> Lean 4` Exporter** (full `0x01..0x19` coverage + `#print axioms` gate)<br>3. **Baseline Nonlinear Pipeline** (`0x0A PolyCone` quadratic/quartic SOS + `0x0B IntervalCert` bisection) | - `< 500 ms` p95 single-function incremental re-verify on 1M-LOC synthetic monorepo<br>- 100% of `std.*` & M33 benchmark `GFC1 v2` certificates pass air-gapped Lean 4 audit with zero `sorryAx`<br>- `+0 LOC` Wall 2 TCB verified by CI diff gate |
| **`v2.0` (Frontier)** | 1. **AI CEGIS v2** (Profile S 50M–150M local model trained on v1.5 `GFC1 v2` traces + `MARCO` MUS)<br>2. **L3 Cross-Commit CHC / Spacer Frame Warm-Starting**<br>3. **Transcendental `MetiTarski` Rational Envelopes** (`std.math.exact` Lean-4-verified Padé/Taylor library) | - $\ge 60\%$ reduction in manual loop-invariant annotations across financial/control benchmark suite<br>- $\ge 5\times$ speedup on cross-commit CHC/Spacer re-verification<br>- Zero soundness regressions under hostile fuzzing & cache-poisoning chaos tests |

### 7.3 Constitutional Law Compliance Sign-Off

| Constitutional Principle | Track B5 Verification | Status |
| :--- | :--- | :---: |
| **Law 11 (Five Mathematical & Physical Impossibilities)** | Explicitly honors `QF_NIA` / Richardson undecidability; bounded budgets with honest `E-VER-NONLINEAR-BUDGET` + `MARCO` MUS diagnostics | **PASS** |
| **Law 12 (Dual-Wall Architecture)** | All 4 B5 pillars reside strictly in untrusted Wall 1 (or post-Wall-2 offline export); Wall 2 kernel remains frozen at `+0 LOC`, `{syn, sha2}`, `SHA-256` only | **PASS** |
| **Law 13 (Evidence Lattice Integrity)** | AI hints, cached blobs, and numerical SDP/dReal outputs NEVER bypass Wall 2 to claim `Proven`; `0xFF DevHole` rejected in `--strict` and Lean export | **PASS** |
| **Universe Closure #1 (Hash Partition)** | `BLAKE3` strictly confined to non-TCB cache keys (`GIFT:CACHE:*:V1\0`); Wall 2 remains `SHA-256` only (`GIFT:WALL2:*:V2\0`) | **PASS** |
| **Pure Design Discipline** | Zero implementation code; complete formal semantics, wire bindings, threat model, and phased exit gates | **PASS** |
