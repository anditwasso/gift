# 57. Engineering Detail: Wall 1 $\longrightarrow$ Wall 2 `GFC1 v2` Binary Protocol, Certificate Translation, Iterative Verifier State Machine & `GFTPC001` Proof-Cache Security

> **Status:** Milestone 38 — **Pure Design Only (Zero Rust Implementation)**  
> **Scope:** Byte-exact binary wire protocol (`GFC1 v2`), deterministic Wall 1 (`gift-verify`, 6-engine untrusted orchestrator) $\to$ `GFC1 v2` certificate translation, linear-time non-recursive Wall 2 (`gift-verifier`, strictly `{syn, sha2}` TCB) verification state machine, and `GFTPC001` proof-cache tamper-resistance & invalidation.  
> **Authoritative SSOT Anchors:**  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L02, L09, L11, L12, L13, L14, L20, L22, L25)  
> - `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2` `0x01..0x19` + `0xFF`, 80B LE header, SHA-256 vs. BLAKE3 split, `{syn, sha2}` TCB governance)  
> - `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md` (6-Engine Orchestrator, Proof-Erasure Barrier, Evidence Lattice, AI CEGIS `spec_immutable: true`)  
> - `46_FULL_STACK_IR_ARCHITECTURE_HIR_CIR_MEMIR_M0ANF.md` (`M0-ANF` 5-shape acyclic verification kernel)  
> - `54_COMPLETE_12_LAYER_LANGUAGE_STACK_PARETO_MASTER_AUDIT.md` (Layer 6 Formal Verification & Wall 2 Parity)

---

## Executive Overview & Trust-Boundary Architecture

Gift v1.0 enforces a strict **Two-Wall Verification Architecture** that decouples **untrusted proof discovery** (millions of lines of heuristic SMT solvers, CHC engines, SDP/CAD nonlinear search, AI CEGIS lemma synthesis, and disk caching) from **trusted proof checking** (a small, deterministic, zero-solver, `#![forbid(unsafe_code)]` kernel whose entire external crate closure is locked to **`{syn, sha2}`**).

```text
┌───────────────────────────────────────────────────────────────────────────────────┐
│ WALL 1 — UNTRUSTED PROOF ORCHESTRATOR (`gift-verify`, P6)                         │
│                                                                                   │
│  [M0-ANF + Spec] ──► Cache Lookup (.gift_cache/proofs.bin :: GFTPC001, BLAKE3)    │
│        │                 │ (Hit: candidate GFC1 v2 blob — NEVER trusted in strict)│
│        ▼ (Miss)          ▼                                                        │
│  6-Engine Portfolio:                                                              │
│    E1: Tier 1 In-Process (CDCL+EUF+ADT+IDL) + cvc5/carcara Alethe + z3 MUS        │
│    E2: z3 Spacer CHC + Stage 0 Structural Frame (4 ground Hoare VCs)              │
│    E3: QF_NIA / CAD / SOS (PolyCone 0x0A + IntervalCert 0x0B)                     │
│    E4: WF1 Liveness & Ranking (5 ground VCs: VC-L1..VC-L5)                        │
│    E5: 5A k-Way Self-Composition (2x..4x)  |  5B Chaos DST (Evidence::Dst ONLY)   │
│    E6: Tier 3 Lean 4 / Rocq Export (6A: GFC1 v2 | 6B: VerifiedModulo)             │
│    + AI CEGIS Ghost-Lemma Synthesis (spec_immutable: true -> 0x02 Rup cut)        │
│        │                                                                          │
│        ▼  Hash-Consed Topological DAG Serialization + Proof Erasure               │
└────────┼──────────────────────────────────────────────────────────────────────────┘
         │  Byte Stream: `GFC1 v2` (SHA-256 ONLY, <= 16 MiB, zero tree blowup)
         ▼  ══════════════════════ AIR-GAPPED TCB BOUNDARY ══════════════════════
┌───────────────────────────────────────────────────────────────────────────────────┐
│ WALL 2 — TRUSTED COMPUTING BASE (`gift-verifier`, P8)                             │
│  • Closed dependency set: `{syn, sha2}` ONLY (zero blake3, zero solvers, zero I/O)│
│  • `#![forbid(unsafe_code)]`, zero panics, zero floats, zero recursion            │
│  • Independent `syn` parse of emitted Rust-0 `core_m0` + VC re-extraction         │
│  • Iterative topological DAG checker: O(|V| + |E|) time, O(|V|) memory            │
│  • Mandatory re-verification under `--strict`/`--release` (ignores GFTPC001)      │
└───────────────────────────────────────────────────────────────────────────────────┘
```

### Section 0: SSOT Reconciliation Lock (Law 25 — Zero-Drift Alignment)

To guarantee zero cross-document drift between `04_WALL2_WIRE_CRYPTO_REGISTRY.md`, `42_AUDIT_SPEC_EVIDENCE_LATTICE_AND_WALL2_RULES.md`, and this specification, two design reconciliations are explicitly locked up front:

1. **Header & DAG Root/Node Commitments:**
   - The fixed outer file header remains **strictly 80 bytes little-endian** per Doc 04 (`magic = b"GFC1"`, `version = 2`, `flags`, `total_len`, `section_count`, `ast_fn_sha256`, `vc_sha256`), preserving binary container compatibility across all 12 Gift wire formats.
   - Immediately following the section directory, **mandatory Section `0x0001 META`** carries the exact DAG and IR commitments: `m0_anf_sha256` (`[u8; 32]`), `spec_sha256` (`[u8; 32]`), `node_count` (`u32`, total hash-consed DAG nodes `term_count + clause_count + step_count`), and `root_id` (`u32`, final $\bot$-deriving step index), alongside `evidence_tier`, `vc_kind`, and dependency tier records. All header and `META` bytes are jointly authenticated by the trailing 32-byte `file_sha256`.
2. **Canonical Opcode Registry (`0x01..0x19` + `0xFF`) vs. Proof-Erasure Aliases:**
   - Per Doc 04 and Doc 42, Wall 2's closed opcode table is **permanently frozen** at `0x01..0x0B`, `0x10..0x19`, and dev-only `0xFF` (`0x00`, `0x0C..0x0F`, `0x1A..0xFE` fail closed with `E-TCB-UNKNOWN-OPCODE`):
     - **`QF_LIA` / `QF_IDL`** is discharged by **`0x06 Farkas`** (exact `I256` linear combination refutation) — *not* `0x05` (which is `AdtDisj`).
     - **`QF_BV`** (fixed-width bitvectors) is bit-blasted in Wall 1 into Tseitin propositional clauses and discharged by **`0x02 Rup`** — *not* `0x06` (which is `Farkas`), adding **+0 bitvector opcodes** to Wall 2.
     - **`PolyCone` SOS** is **`0x0A PolyCone`** (exact sparse Positivstellensatz over in-crate safe `BigInt`) — *not* `0x0E` (which is `RESERVED_FAIL_CLOSED`).
     - **`IntervalCert`** is **`0x0B IntervalCert`** (exact `BigRat` binary box-subdivision & affine/Taylor enclosure).
     - **`EuclidScale`** is **`0x08 EuclidScale`** (exact `I256` single-rounding `Decimal<S>` / `FxQuote` division).
     - **`SelfComp` ($k$-Way Self-Composition)** and **`WF1Rank` (Liveness/Ranking)** consume **+0 dedicated Wall 2 opcodes**: they lower via **Proof Erasure** into standard ground VCs bound by `vc_kind` in `0x0001 META` (`0x06 SelfComp` / `0x05 WF1Rank`) and discharged strictly via `0x01..0x0B` and `0x10..0x19` (keeping `0x12 MapEmpty` and `0x15 MapDelta` intact for ground collection axioms).

---

## 1. Byte-Exact `GFC1 v2` Binary Wire Format

### 1.1 Cryptographic Framing & Domain Separation (`SHA-256` Only)

Wall 2 (`gift-verifier`) uses **SHA-256 exclusively** (`sha2` crate; zero `blake3`). Every cryptographic digest in `GFC1 v2` is computed over the **prefix-free injective length-prefixed framing** $\mathcal{E}(D, [f_1, \dots, f_k])$:

$$\mathcal{E}(D, [f_1, \dots, f_k]) \;=\; \text{u16\_le}(|D|) \;\parallel\; D \;\parallel\; \text{u32\_le}(k) \;\parallel\; \big\|_{i=1}^{k} \Big(\text{tag}_i \;\parallel\; \text{u32\_le}(|f_i|) \;\parallel\; f_i\Big)$$

where $D$ is a NUL-terminated ASCII domain tag strictly matching `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`, $\text{tag}_i \in [0\text{x}01, 0\text{xFF}]$ is a 1-byte field discriminant, and all lengths are unsigned little-endian integers.

| Digest Field | Location | Exact Domain Tag $D$ | Framed Payload Fields $[f_1, \dots, f_k]$ |
|---|---|---|---|
| `file_sha256` | `GFC1 v2` Trailer (`total_len - 32..total_len`) | `"GIFT:GFC1:FILE:V2\0"` | `[0x01: raw_bytes[0 .. total_len - 32]]` |
| `ast_fn_sha256` | `GFC1 v2` Header (`0x10..0x2F`) | `"GIFT:FN:V1\0"` | `[0x01: fn_path, 0x02: canonical_syn_rust0_tokens]` |
| `vc_sha256` | `GFC1 v2` Header (`0x30..0x4F`) | `"GIFT:VC:V1\0"` | `[0x01: vc_kind, 0x02: m0_anf_sha256, 0x03: spec_sha256, 0x04: canonical_vc_cnf]` |
| `m0_anf_sha256` | Section `0x0001 META` (`0x00..0x1F`) | `"GIFT:M0ANF:V1\0"` | `[0x01: fn_sig_types, 0x02: canonical_m0_anf_5shape_dag]` |
| `spec_sha256` | Section `0x0001 META` (`0x20..0x3F`) | `"GIFT:SPEC:V1\0"` | `[0x01: spec_name, 0x02: canonical_spec_expr_ast, 0x03: callee_spec_summary_hashes]` |
| `pred_ast_sha256` | Section `0x0005 WITNESS` (`0x00..0x1F`) | `"GIFT:PRED:V1\0"` | `[0x01: pred_name, 0x02: canonical_cir_pred_ast]` |

*Prefix-Free Injectivity Property:* Because $|D|$, $k$, each $\text{tag}_i$, and each $|f_i|$ are committed before their variable-length payloads, no two distinct tuples $(D, [f_1, \dots, f_k]) \neq (D', [f'_1, \dots, f'_{k'}])$ can produce identical input byte strings to SHA-256, eliminating concatenation ambiguity and length-extension collisions.

### 1.2 File Envelope, 80-Byte Fixed Header & Section Directory

A `GFC1 v2` certificate is a single contiguous little-endian byte slice `B[0..total_len]` structured as:

```text
+-----------------------------------------------------------------------+
| Offset 0x00..0x4F (80 bytes)   : Fixed GFC1 v2 File Header            |
+-----------------------------------------------------------------------+
| Offset 0x50..0x50+16*S-1       : Sorted Section Directory (S entries) |
+-----------------------------------------------------------------------+
| Section 0x0001 META            : DAG commitments, EvidenceTier, Deps  |
| Section 0x0002 TERMS           : Hash-consed topo-sorted DAG pool     |
| Section 0x0003 CLAUSES         : Canonical ascending-literal clauses  |
| Section 0x0004 STEPS           : Proof steps (opcodes 0x01..0x19,0xFF)|
| Section 0x0005 WITNESS (opt)   : AntiTautologyWitness (if flags & 1)  |
+-----------------------------------------------------------------------+
| Offset total_len-32..total_len : Trailing 32B `file_sha256`           |
+-----------------------------------------------------------------------+
```

#### Table 1.2A: 80-Byte Fixed LE Header (`B[0x00..0x4F]`)

| Byte Offset | Size | Field Name | Type | Exact Canonical Constraint |
|---|---|---|---|---|
| `0x00..0x03` | 4 B | `magic` | `[u8; 4]` | Must equal `b"GFC1"` (`[0x47, 0x46, 0x43, 0x31]`) |
| `0x04..0x05` | 2 B | `version` | `u16` LE | Must equal `0x0002` (`v2`; `v1` rejected under v1.0 strict) |
| `0x06..0x07` | 2 B | `flags` | `u16` LE | Bit 0: `FLAG_HAS_WITNESS` (`0x0001`)<br>Bit 1: `FLAG_ALLOW_DEV_HOLES` (`0x0002`, banned in `--strict`/`--release`)<br>Bit 2: `FLAG_HAS_M0ANF_BINDING` (`0x0004`, must be `1` in `v2`)<br>Bit 3: `FLAG_HAS_EVIDENCE_META` (`0x0008`, must be `1` in `v2`)<br>Bits 4..15: **MUST BE `0`** (`E-TCB-NONZERO-RESERVED`) |
| `0x08..0x0B` | 4 B | `total_len` | `u32` LE | Must equal `B.len()`, with `112 <= total_len <= MAX_GFC1_BYTES (16 MiB)` |
| `0x0C..0x0D` | 2 B | `section_count` | `u16` LE | Must satisfy `4 <= section_count <= 5` (or `<= MAX_SECTIONS = 16` for forward parser check; `v2` requires exact set `{0x0001..0x0004}` + optional `0x0005` iff `flags & 1`) |
| `0x0E..0x0F` | 2 B | `reserved` | `u16` LE | Must equal `0x0000` |
| `0x10..0x2F` | 32 B | `ast_fn_sha256` | `[u8; 32]` | SHA-256 (`"GIFT:FN:V1\0"`) of emitted Rust-0 `core_m0` function AST |
| `0x30..0x4F` | 32 B | `vc_sha256` | `[u8; 32]` | SHA-256 (`"GIFT:VC:V1\0"`) binding `(vc_kind, m0_anf_sha256, spec_sha256, vc_cnf)` |

#### Table 1.2B: 16-Byte Section Directory Entry (`B[0x50 + 16*i .. 0x50 + 16*(i+1)]`)

| Rel. Offset | Size | Field Name | Type | Exact Canonical Constraint |
|---|---|---|---|---|
| `+0x00..+0x01` | 2 B | `section_tag` | `u16` LE | Strictly ascending (`tag[i-1] < tag[i]`): `0x0001 META`, `0x0002 TERMS`, `0x0003 CLAUSES`, `0x0004 STEPS`, `0x0005 WITNESS` |
| `+0x02..+0x03` | 2 B | `section_flags` | `u16` LE | Must equal `0x0000` |
| `+0x04..+0x07` | 4 B | `offset` | `u32` LE | Zero-slack contiguity: `offset[0] == 80 + 16 * section_count`; `offset[i] == offset[i-1] + length[i-1]` |
| `+0x08..+0x0B` | 4 B | `length` | `u32` LE | Exact byte length of section payload; `offset[S-1] + length[S-1] == total_len - 32` |
| `+0x0C..+0x0F` | 4 B | `entry_count` | `u32` LE | Exact logical record count (`1` for `META`, `term_count` for `TERMS`, `clause_count` for `CLAUSES`, `step_count` for `STEPS`, `1` for `WITNESS`) |

*Zero-Slack Rule:* No padding bytes are permitted between the section directory and section 0, between consecutive sections, or between the last section and the 32-byte `file_sha256` trailer. Every section decoder must terminate with `remaining_bytes == 0` (`E-TCB-TRAILING-BYTES`).

---

### 1.3 Section `0x0001 META` — DAG Commitments & Evidence Lattice Binding

Section `0x0001 META` binds the `M0-ANF` IR hash, the `spec` AST hash, the exact DAG node count and root step index, the resulting `EvidenceTier`, and all imported lemma dependencies:

| Rel. Offset | Size | Field Name | Type | Semantics & Validation Rule |
|---|---|---|---|---|
| `+0x00..+0x1F` | 32 B | `m0_anf_sha256` | `[u8; 32]` | SHA-256 (`"GIFT:M0ANF:V1\0"`) of the Zone A `M0-ANF` 5-shape DAG; independently recomputed from `syn` AST by Wall 2 |
| `+0x20..+0x3F` | 32 B | `spec_sha256` | `[u8; 32]` | SHA-256 (`"GIFT:SPEC:V1\0"`) of the canonical `spec` clause AST + callee `SpecSummaryHash` list |
| `+0x40..+0x43` | 4 B | `node_count` | `u32` LE | Must equal `checked_add(term_count, clause_count, step_count)` from directory entries `0x0002..0x0004` |
| `+0x44..+0x47` | 4 B | `root_id` | `u32` LE | Must equal `step_count - 1` (`step_count >= 1`); step `root_id` must derive the empty clause $\bot$ (`lit_count == 0`) |
| `+0x48` | 1 B | `evidence_tier` | `u8` | `0x01 = Proven`, `0x02 = Dst` (no `STEPS` claim of `Proven`), `0x03 = Trust` (requires `reason`/`ticket`/`expires`), `0xFF = DevHoleTainted` |
| `+0x49` | 1 B | `vc_kind` | `u8` | `0x01 = PostCond`, `0x02 = Invariant`, `0x03 = Conservation`, `0x04 = VerifyIngress`, `0x05 = WF1Rank`, `0x06 = SelfComp`, `0x07 = SchemaLens`, `0x08 = SliceFrame` |
| `+0x4A..+0x4B` | 2 B | `dep_count` | `u16` LE | Number of imported lemma/spec dependencies (`dep_count <= 256`) |
| `+0x4C..` | `36 * dep_count` B | `deps[dep_count]` | Array | Each 36B entry: `dep_spec_sha256: [u8; 32]`, `dep_tier: u8` (`0x01..0x03`), `reserved: [u8; 3] = [0; 3]`. **Law 13 Check:** If `evidence_tier == 0x01 (Proven)`, every `deps[i].dep_tier` MUST equal `0x01`; else reject with `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`. |

---

### 1.4 Canonical Varint & Exact Multi-Precision Number Encodings

Proof streams (`0x0002 TERMS`, `0x0003 CLAUSES`, `0x0004 STEPS`, `0x0005 WITNESS`) use compact canonical encodings for indices and arbitrary-precision integers:

1. **Canonical ULEB128 (`uleb128`, up to 32-bit `u32`):**
   - At most 5 bytes. Continuation bit is `0x80`; payload is 7 bits per byte (little-endian).
   - **Strict Minimality:** If `len > 1`, the final byte MUST be non-zero (`last_byte != 0x00`). For the 5th byte, upper 4 bits MUST be zero (`b4 <= 0x0F`). Any overlong or overflowing encoding fails immediately with `E-TCB-NONCANONICAL-VARINT`.
2. **Canonical SLEB128 (`sleb128`, up to 128-bit `i128`):**
   - At most 19 bytes. Sign-extension minimality: if `len > 1`, the final byte's sign bit (`0x40`) must NOT be redundant with the previous byte's MSB (`0x40` of `b[n-2]`).
3. **Fixed `I256` (`i256_le`, 32 bytes):**
   - Two's-complement little-endian `[u64; 4]` (`lo, mid1, mid2, hi`). Used in `0x06 Farkas` and `0x08 EuclidScale` for branchless constant-time checked arithmetic without heap allocation.
4. **Canonical Safe `BigInt` (`bigint_bin`, used in `0x0A PolyCone` & `0x0B IntervalCert`):**
   - `sign: u8` (`0x00 = Zero`, `0x01 = Positive`, `0x02 = Negative`; any other value fails closed), followed by `limb_count: uleb128` (MUST be `0` iff `sign == 0x00`, `>= 1` otherwise, capped at `MAX_BIGINT_LIMBS = 128` = 8,192 bits), followed by `limb_count` little-endian `u64` limbs where the most-significant limb MUST be non-zero (`limbs[limb_count - 1] != 0`).
5. **Canonical Safe `BigRat` (`bigrat_bin`, used in `0x0B IntervalCert`):**
   - `num: bigint_bin` followed by `den: bigint_bin`.
   - **Strict Canonical Invariants:** `den.sign == 0x01` (strictly positive), `gcd(|num|, den) == 1` (checked by Wall 2 via iterative binary GCD — zero recursion), and if `num == 0`, `den` MUST equal `1`.

---

### 1.5 Section `0x0002 TERMS` — Hash-Consed Topological DAG Proof-Term Pool

To eliminate exponential tree blowup on shared subexpressions (e.g., `M0-ANF` let-bindings, `Decimal<S>` intermediate products, and `BoundedMap` state chains), every logical term lives in a **flat, hash-consed, topologically sorted DAG array** `Terms[0..term_count]`.

#### Core DAG Invariants
- **Strict Acyclicity by Index Order:** For every term `t` at index `i`, every referenced child term index `c` MUST satisfy `c < i`. Because indices strictly decrease along every edge, cycles are syntactically impossible and every traversal is a single forward (`0..term_count`) or backward (`(0..term_count).rev()`) linear loop with zero recursion.
- **Structural Sharing (Hash-Consing):** Wall 1 maintains a hash-consing table `HashMap<CanonicalTermKey, TermId>` during translation; identical subterms share a single `TermId` (`u32`). Even a depth-$D$ diamond expression with $2^D$ paths occupies strictly $O(D)$ bytes on the wire.
- **Static Sort Typing:** Every `TermId` has a deterministic sort `SortTag: u8`: `0x01 Bool`, `0x02 Int`, `0x03 Bv(width: u16)`, `0x04 Adt(type_id: u32)`, `0x05 Slice`, `0x06 Map`, `0x07 Set`, `0x08 Vec`, `0x09 Slab`. Wall 2 computes and caches `term_sort[i]` during the linear load pass; any sort mismatch fails closed with `E-TCB-SORT-MISMATCH`.

#### Table 1.5: Byte-Exact `TermTag` Encodings in Section `0x0002 TERMS`

Section `0x0002 TERMS` begins with a compact Symbol Table (`sym_count: uleb128`, each entry `len: uleb128` + NUL-free UTF-8 bytes, `len <= MAX_SYM_LEN = 4096`), followed by `term_count` contiguous `TermRecord` entries:

| `TermTag` (`u8`) | Name | Exact Binary Payload | Result Sort | Topological & Canonical Constraints |
|---|---|---|---|---|
| `0x01` | `BoolConst` | `val: u8` (`0x00 = false`, `0x01 = true`) | `Bool` | `val <= 1` |
| `0x02` | `IntConst` | `val: bigint_bin` | `Int` | Canonical `bigint_bin` |
| `0x03` | `VarSym` | `sym_id: uleb128`, `sort: SortTag`, `[bv_w: u16 if Bv \| ty_id: u32 if Adt]` | `sort` | `sym_id < sym_count` |
| `0x04` | `App` | `sym_id: uleb128`, `ret_sort: SortTag`, `argc: uleb128`, `args: [uleb128; argc]` | `ret_sort` | `argc <= 64`, all `args[k] < i` |
| `0x05` | `Eq` | `lhs: uleb128`, `rhs: uleb128` | `Bool` | `lhs < i`, `rhs < i`, `sort(lhs) == sort(rhs)`, canonical order `lhs <= rhs` |
| `0x06` | `Not` | `inner: uleb128` | `Bool` | `inner < i`, `sort(inner) == Bool` |
| `0x07` | `LinearLe` | `k: i256_le`, `n: uleb128`, `[(var_id: uleb128, coeff: i256_le); n]` | `Bool` | Represents $\sum_{j=0}^{n-1} c_j \cdot v_j \le k$; strictly ascending `var_id` (`v_0 < v_1 < ...`), all `v_j < i`, `sort(v_j) == Int`, all `coeff != 0` |
| `0x08` | `ArithBin` | `op: u8` (`0=Add,1=Sub,2=Mul,3=DivEuclid,4=RemEuclid`), `lhs: uleb128`, `rhs: uleb128` | `Int` | `lhs < i`, `rhs < i`, both `Int` |
| `0x09` | `BvBit` | `bv_term: uleb128`, `bit_idx: u16` LE | `Bool` | `bv_term < i`, `sort(bv_term) == Bv(w)`, `bit_idx < w` (bit-blasting wire leaf) |
| `0x0A` | `AdtCtor` | `type_id: u32` LE, `ctor_tag: u16` LE, `argc: uleb128`, `args: [uleb128; argc]` | `Adt(type_id)` | All `args[k] < i` |
| `0x0B` | `AdtField` | `adt_term: uleb128`, `field_idx: u16` LE, `field_sort: SortTag` | `field_sort` | `adt_term < i`, `sort(adt_term) == Adt(_)` |
| `0x0C` | `SliceLen` | `slice_term: uleb128` | `Int` | `slice_term < i`, `sort(slice_term) == Slice` |
| `0x0D` | `CollOp` | `coll_op: u8` (`0=MapEmpty, 1=MapGet, 2=MapPut, 3=MapDel, 4=MapLen, 5=MapSum, 6=SetEmpty, 7=SetMem, 8=SetIns, 9=SetDel, 10=VecLen, 11=VecGet, 12=VecPush, 13=VecPop, 14=VecSet, 15=SlabApply, 16=SlabUndo`), `ret_sort: SortTag`, `argc: uleb128`, `args: [uleb128; argc]` | `ret_sort` | Exact arity & sort check per `coll_op`; all `args[k] < i` |
| `0x0E` | `PolyExpr` | `mono_count: uleb128`, `[(coeff: bigint_bin, deg_count: uleb128, [(var_id: uleb128, exp: uleb128); deg_count]); mono_count]` | `Int` | Strictly sorted monomials (graded reverse lexicographic); strictly ascending `var_id < i` per monomial; `exp >= 1`, `coeff != 0` |

---

### 1.6 Section `0x0003 CLAUSES` — Canonical Clause Pool

Literals are encoded as unsigned 32-bit integers:

$$\text{Lit}(\text{term\_id}, \text{neg}) \;=\; (\text{term\_id} \ll 1) \;\mid\; (\text{if } \text{neg} \text{ then } 1 \text{ else } 0)$$

- `lit >> 1` MUST be `< term_count` and have `Sort::Bool`.
- Negation is bitwise XOR: `neg(lit) = lit ^ 1`.
- Each clause `c` in `0..clause_count` is encoded as:
  - `lit_count: uleb128` (`<= MAX_LITS_PER_CLAUSE = 4_096`; `0` represents the empty clause $\bot$)
  - `lits: [uleb128; lit_count]` — **strictly ascending** (`lits[j] < lits[j+1]`), guaranteeing canonical representation and $O(\text{len})$ duplicate detection.

---

### 1.7 Section `0x0004 STEPS` — Byte-Exact Encoding of Every Opcode (`0x01..0x19` + `0xFF`)

Section `0x0004 STEPS` contains `step_count` sequential proof steps (`step_idx = 0..step_count`). Every step begins with a fixed 9-byte framing header:

| Rel. Offset | Size | Field | Type | Invariant |
|---|---|---|---|---|
| `+0x00` | 1 B | `opcode` | `u8` | Must be in `{0x01..0x0B, 0x10..0x19}` (or `0xFF` iff `--dev` + `FLAG_ALLOW_DEV_HOLES`) |
| `+0x01..+0x04` | 4 B | `out_clause_id` | `u32` LE | Index into Section `0x0003 CLAUSES` (`< clause_count`) derived by this step |
| `+0x05..+0x08` | 4 B | `payload_len` | `u32` LE | Exact byte length of opcode payload (`offset + 9 + payload_len <= section_end`); decoder must consume **exact** `payload_len` bytes |

Every `premise_step_id` referenced inside a step payload MUST satisfy `premise_step_id < cur_step_idx` (enforcing topological proof DAG order and zero forward references).

#### Complete Byte-Exact Opcode Specification Table

| Opcode | Name | Exact Binary Payload Format | Wall 2 Deterministic Verification Condition |
|---|---|---|---|
| **`0x01`** | **`Input`** | `vc_clause_idx: uleb128` | Asserts `Clauses[out_clause_id]` is byte-identical to clause `vc_clause_idx` of the canonical CNF independently extracted by Wall 2's `ExtractVC(M0-ANF, Spec)`. |
| **`0x02`** | **`Rup`** *(Propositional, Bit-Blasted `QF_BV` & AI CEGIS Cut)* | `hint_count: uleb128` ($\le 1024$), `hints: [uleb128; hint_count]` (each `< cur_step`) | Reverse Unit Propagation: assume $\neg l$ for every $l \in C_{\text{out}}$; iterate `h` in `hints`; for each clause $C_h$, verify at most 1 literal is unassigned (unit-propagate it) until some $C_h$ has all literals falsified (conflict $\bot$). Zero search! |
| **`0x03`** | **`EqChain`** *(EUF Symmetry, Transitivity, Congruence)* | `edge_count: uleb128` ($\le 1024$), followed by `edge_count` edges:<br>• `kind: u8` (`0=Direct, 1=Sym, 2=Cong`)<br>• If `Direct`/`Sym`: `eq_lit: uleb128` (must appear negated in $C_{\text{out}}$)<br>• If `Cong`: `app_lhs: uleb128`, `app_rhs: uleb128`, `argc: uleb128`, `arg_subchains: [subchain_ref; argc]` | Verifies the positive conclusion literal `(a = b)` in $C_{\text{out}}$ is connected from `a` to `b` by the exact sequence of negated equality premises in $C_{\text{out}}$ and congruent function applications with matching `sym_id` and `argc`. |
| **`0x04`** | **`AdtInj`** *(ADT Constructor Injectivity)* | `ctor_eq_lit: uleb128`, `field_idx: u16` LE, `field_eq_lit: uleb128` | Verifies $C_{\text{out}} = \{\neg(C(\vec{x}) = C(\vec{y})),\; x_{\text{field\_idx}} = y_{\text{field\_idx}}\}$ where both sides share identical `(type_id, ctor_tag)` and `field_idx < argc`. |
| **`0x05`** | **`AdtDisj`** *(ADT Constructor Distinctness)* | `ctor_a_term: uleb128`, `ctor_b_term: uleb128` | Verifies `Terms[ctor_a]` and `Terms[ctor_b]` are `AdtCtor` terms of the same `type_id` with `ctor_tag_a != ctor_tag_b`, and $C_{\text{out}} = \{\neg(a = b)\}$. |
| **`0x06`** | **`Farkas`** *(`QF_LIA` / `QF_IDL` Exact `I256`)* | `term_count: uleb128` ($\le 1024$), `[(ineq_lit: uleb128, weight: i256_le); term_count]` | Verifies every `weight > 0` (`I256`), every `ineq_lit` is a `LinearLe` ($\sum a_{ij} x_j \le k_i$, or negated strict `>` normalized to $\le$ via $-1$ for integers) appearing negated in $C_{\text{out}}$; accumulates $\sum_i w_i a_{ij} = 0$ for every variable $x_j$ and $\sum_i w_i k_i < 0$ using checked `I256` arithmetic (overflow fails closed!). |
| **`0x07`** | **`SliceLen`** *(Slice / String Length & Split)* | `rule_kind: u8` (`0=NonNeg, 1=SplitSum, 2=SubsliceBound`), `slice_terms: [uleb128; 1..3]` | `0`: derives `0 <= len(s)`; `1`: derives `len(left) + len(right) == len(s)` for `split_at(s, mid)`; `2`: derives `len(s[lo..hi]) == hi - lo` under `0 <= lo <= hi <= len(s)`. |
| **`0x08`** | **`EuclidScale`** *(Exact `I256` `Decimal<S>` / `FxQuote` Rounding)* | `a_term: uleb128`, `b_term: uleb128`, `d_term: uleb128`, `q_term: uleb128`, `r_term: uleb128`, `round_mode: u8` (`0=Trunc, 1=Floor, 2=Ceil, 3=HalfEven`) | Verifies $C_{\text{out}}$ encodes the exact `I256` Euclidean scaling axiom: $d > 0 \implies (a \cdot b = q \cdot d + r) \land \text{RoundBound}(a \cdot b, d, q, r, \text{round\_mode})$, matching `gift-core-axioms::kernels::decimal` bit-for-bit across Rust-0 AOT and `GFVM1`. |
| **`0x09`** | **`NonNegMul`** *(Sign-Monotone Product)* | `x_term: uleb128`, `y_term: uleb128`, `sign_flags: u8` (bit 0: `x_nonneg`, bit 1: `y_nonneg`) | Derives $(x \ge 0 \land y \ge 0 \implies x \cdot y \ge 0)$ or the corresponding sign-flipped variant $(x \le 0 \land y \ge 0 \implies x \cdot y \le 0$, etc.) as a ground clause. |
| **`0x0A`** | **`PolyCone`** *(Sparse Positivstellensatz / SOS over Safe `BigInt`)* | `c0: bigint_bin` ($>0$), `sos_cnt: uleb128`, `[(c_i: bigint_bin, q_i_poly_term: uleb128); sos_cnt]`, `cone_cnt: uleb128`, `[(prod_cnt: uleb128, [ineq_lit: uleb128; prod_cnt], lam_j_poly_term: uleb128); cone_cnt]`, `ideal_cnt: uleb128`, `[(eq_lit: uleb128, mu_k_poly_term: uleb128); ideal_cnt]` | Verifies `c0 > 0`, all `c_i >= 0`, all `lam_j` are explicit sums of squares with non-negative `BigInt` weights, all `ineq_lit` ($g_m \ge 0$) and `eq_lit` ($h_k = 0$) appear negated in $C_{\text{out}}$, and expands the sparse polynomial identity $\sum c_i q_i^2 + \sum \lambda_j \prod g_m + \sum \mu_k h_k + c_0 \equiv 0$ in exact `BigInt` (zero floats!). |
| **`0x0B`** | **`IntervalCert`** *(Exact `BigRat` Box-Subdivision & Taylor Enclosure)* | `dim: u16` LE ($\le 16$), `var_ids: [uleb128; dim]`, `root_box: [(lo: bigrat_bin, hi: bigrat_bin); dim]`, `target_poly_term: uleb128`, `node_count: uleb128` ($\le 4096$), flat post-order array `nodes[node_count]`:<br>• `0x01 Leaf`: `enclosure_kind: u8` (`0=DirectInterval, 1=Affine, 2=Taylor2`), `lo_witness: bigrat_bin`, `hi_witness: bigrat_bin`<br>• `0x02 Split`: `axis: u16` LE (`< dim`), `pivot: bigrat_bin`, `left_idx: uleb128` (`< idx`), `right_idx: uleb128` (`< idx`) | Iteratively checks in a single post-order pass: (a) every `Split` satisfies `box[left].hi[axis] == pivot == box[right].lo[axis]` and agrees on all other axes (zero gaps!), (b) every `Leaf` evaluates `target_poly_term` via exact `BigRat` interval/affine/Taylor arithmetic proving `hi_eval < 0` (contradicting `target >= 0`), and (c) `nodes[node_count - 1].box == root_box`. |
| **`0x0C..0x0F`** | `RESERVED_FAIL_CLOSED` | *(none)* | Unconditional reject: `E-TCB-UNKNOWN-OPCODE`. |
| **`0x10`** | **`OptExhaust`** | `opt_term: uleb128`, `val_term: uleb128` | Derives `opt == None \/ opt == Some(val)` (Option exhaustiveness). |
| **`0x11`** | **`CollBounds`** | `coll_term: uleb128`, `cap_const: uleb128` | Derives `0 <= len(coll) <= cap_const` for `BoundedMap`/`BoundedSet`/`BoundedVec`. |
| **`0x12`** | **`MapEmpty`** | `map_term: uleb128`, `key_term: uleb128` | Derives `get(MapEmpty, k) == None` and `len(MapEmpty) == 0` and `sum(MapEmpty) == 0`. |
| **`0x13`** | **`MapRoW`** *(Read-over-Write)* | `map_term: uleb128`, `k1: uleb128`, `v1: uleb128`, `k2: uleb128` | Derives `(k1 == k2 ==> get(put(m, k1, v1), k2) == Some(v1))` and `(k1 != k2 ==> get(put(m, k1, v1), k2) == get(m, k2))`. |
| **`0x14`** | **`MapDel`** | `map_term: uleb128`, `k1: uleb128`, `k2: uleb128` | Derives `(k1 == k2 ==> get(del(m, k1), k2) == None)` and `(k1 != k2 ==> get(del(m, k1), k2) == get(m, k2))`. |
| **`0x15`** | **`MapDelta`** *(Conservation Sum Delta)* | `map_term: uleb128`, `key_term: uleb128`, `old_v: uleb128`, `new_v: uleb128` | Derives `get(m, k) == Some(old_v) ==> sum(put(m, k, new_v)) == sum(m) - old_v + new_v` (and `None` insert / `del` variants), discharging `@conservation` with zero quantifiers. |
| **`0x16`** | **`SetAx`** | `op_kind: u8` (`0=Empty, 1=InsSame, 2=InsDiff, 3=DelSame, 4=DelDiff`), `set_term: uleb128`, `k1: uleb128`, `[k2: uleb128]` | Ground `BoundedSet` membership & cardinality axioms. |
| **`0x17`** | **`VecPushPop`** | `op_kind: u8` (`0=PushLen, 1=PushLast, 2=PushPrev, 3=PopLen, 4=PopLast`), `vec_term: uleb128`, `args...` | Ground `BoundedVec` push/pop length & element preservation axioms. |
| **`0x18`** | **`VecSet`** | `vec_term: uleb128`, `idx1: uleb128`, `val: uleb128`, `idx2: uleb128` | Ground `BoundedVec` read-over-write (`idx1 == idx2` vs `idx1 != idx2`) and length invariance. |
| **`0x19`** | **`SlabUndoInv`** *(HFT `@in_place` Undo Journal)* | `state_term: uleb128`, `journal_term: uleb128`, `entry_count: uleb128` | Derives `apply_undo(mutate(S, journal), journal) == S` for `step_in_place` rollback atomicity on `Reject`. |
| **`0x1A..0x1F`** | `RESERVED_FAIL_CLOSED` | *(none)* | Unconditional reject: `E-TCB-UNKNOWN-OPCODE`. |
| **`0xFF`** | **`DevHole`** *(Dev-Only Escape Hatch)* | `hole_id: u32` LE, `reason_code: u16` LE, `span_id: u32` LE | **HARD-BANNED** under `--strict` and `--release` (`E-VER-WALL2-DEVHOLE-BANNED`, zero override flag). Permitted **only** in `--dev` mode when Header `flags & FLAG_ALLOW_DEV_HOLES != 0`, and taints `evidence_tier = 0xFF`. |
| **`0x00`, `0x20..0xFE`** | `INVALID` | *(none)* | Unconditional fail-closed parse error: `E-TCB-UNKNOWN-OPCODE`. |

---

### 1.8 Section `0x0005 WITNESS` (`AntiTautologyWitness` — Zero-Z3 Non-Vacuity Gate)

Present if and only if Header `flags & FLAG_HAS_WITNESS != 0` (mandatory for all `verify()` ingress predicates and `vc_kind == 0x04 VerifyIngress` to prevent vacuous `false ==> P` or tautological `true` ingress checks):

| Rel. Offset | Size | Field | Type | Validation Rule |
|---|---|---|---|---|
| `+0x00..+0x1F` | 32 B | `pred_ast_sha256` | `[u8; 32]` | Must equal SHA-256 (`"GIFT:PRED:V1\0"`) of the `PredAst` independently extracted from Rust-0 `syn::Expr` by Wall 2 |
| `+0x20..+0x21` | 2 B | `var_count` | `u16` LE | Must equal number of free input variables in `PredAst` (`<= MAX_WITNESS_VARS = 1_024`) |
| `+0x22..` | var | `sat_model` | `[(var_id: uleb128, val: TypedLit); var_count]` | Concrete typed values (`Bool`, `I64`, `I128`, `U64`, `Decimal128`, `BoundedSlice`); Wall 2 evaluates `eval_pred(ast, sat_model) == Ok(true)` with checked-overflow-as-`false` parity |
| *(cont.)* | var | `unsat_model` | `[(var_id: uleb128, val: TypedLit); var_count]` | Concrete typed values; Wall 2 evaluates `eval_pred(ast, unsat_model) == Ok(false)` |

---

### 1.9 Class 1 Hard Wire Caps & Information-Theoretic Preallocation

To guarantee Wall 2 can never OOM or panic on adversarial inputs (`#![forbid(unsafe_code)]`, zero panics), every decoder enforces **Class 1 wire-level bounds** and **information-theoretic preallocation**:

| Constant | Hard Value | Rationale |
|---|---|---|
| `MAX_GFC1_BYTES` | `16_777_216` (16 MiB) | Hard upper bound on input slice `gfc1_bytes.len()` |
| `MAX_SECTIONS` | `16` | Directory cap (`v2` uses 4–5 sections) |
| `MAX_TERMS` | `262_144` | Max hash-consed DAG term nodes |
| `MAX_CLAUSES` | `131_072` | Max canonical clauses |
| `MAX_LITS_PER_CLAUSE` | `4_096` | Max literals in any single clause |
| `MAX_PROOF_STEPS` | `524_288` | Max topological proof steps |
| `MAX_HINTS_PER_STEP` | `1_024` | Max RUP hints / Farkas terms / EqChain edges per step |
| `MAX_SYM_LEN` | `4_096` B | Max UTF-8 symbol identifier length |
| `MAX_WITNESS_VARS` | `1_024` | Max free variables in `AntiTautologyWitness` |
| `MAX_BIGINT_LIMBS` | `128` | Max 8,192-bit `BigInt` magnitude in `0x0A`/`0x0B` |
| `PREALLOC_CAP` | `1_024` | Initial `Vec::with_capacity(count.min(PREALLOC_CAP).min(rem / MIN_ELEM))` |

*Information-Theoretic Allocation Rule:* No header-declared `count` may ever drive an unchecked `Vec::with_capacity(count)`. Every container preallocates at most `min(count, PREALLOC_CAP, remaining_bytes / MIN_ELEM_BYTES)`, growing geometrically only as real verified bytes are consumed.

---

## 2. Exact Wall 1 $\longrightarrow$ `GFC1 v2` Certificate Translation

Wall 1 (`gift-verify`) is **100% untrusted**. Its sole obligation is to translate heterogeneous solver traces into a **closed, hash-consed, topologically sorted `GFC1 v2` DAG** whose `root_id` derives $\bot$ from the exact CNF `ExtractVC(M0-ANF, Spec)` that Wall 2 will independently reconstruct.

### 2.1 Canonical VC Extraction & Hash-Consing Pipeline

Before dispatching to any solver engine, Wall 1 executes the deterministic front-end shared conceptually with Wall 2:
1. **Hash `M0-ANF` and `Spec`:** Compute `m0_anf_sha256` (`"GIFT:M0ANF:V1\0"`) and `spec_sha256` (`"GIFT:SPEC:V1\0"`).
2. **Negate VC & Tseitin-Normalize:** Construct $\Phi_{\text{VC}} = \text{Encode}(M_0) \land \text{Pre} \land \neg \text{Post}$ as a canonical sequence of clauses `[C_0, C_1, ..., C_{m-1}]` in deterministic DFS order over the `M0-ANF` 5-shape DAG. Compute `vc_sha256` over `(vc_kind, m0_anf_sha256, spec_sha256, [C_0..C_{m-1}])`.
3. **Global Hash-Consing Pool (`TermArena`):** Initialize an arena mapping `CanonicalTermKey -> TermId` (`0..`). Every term emitted by any translation pass below is interned through `intern(key)`, which recursively (or bottom-up in Wall 1) ensures children receive strictly smaller IDs than parents (`child_id < parent_id`), guaranteeing zero tree blowup on export.

---

### 2.2 `cvc5` / `carcara` Alethe Proof $\longrightarrow$ `GFC1 v2` DAG Translation

For Engine 1 (`QF_LIA`, `QF_IDL`, `EUF`, `ADT`, `QF_BV`, ground collections), Wall 1 invokes `cvc5 --incremental --lang smt2 --produce-proofs --proof-format=alethe` (via the persistent warm subprocess worker pool, zero C++ FFI) and pre-elaborates/checks the Alethe proof via `carcara` in Wall 1 to eliminate coarse macro-steps before emitting `GFC1 v2`:

#### Step-by-Step Translation Algorithm
1. **Trust / Hole Gate (Zero Proof Laundering):** Scan the elaborated Alethe DAG for any `hole` or `trust` rule.
   - Under `--strict` / `--release`: if any `hole`/`trust` remains, **abort Alethe translation** — route the subgoal to Engine 3 (`PolyCone`/`IntervalCert`) or fail closed (`E-VER-ALETHE-UNELABORATED-HOLE`).
   - Under `--dev`: optionally emit `0xFF DevHole` (tainting `evidence_tier = 0xFF`).
2. **Term Interning (`Alethe Term -> Section 0x0002 TERMS`):** Traverse Alethe's DAG bottom-up, interning every subterm into `TermArena`. Normalize every linear inequality atom into canonical `0x07 LinearLe` ($\sum c_i x_i \le k$ with strictly ascending `var_id`), converting strict integer inequalities $a \cdot x < b$ to $a \cdot x \le b - 1$.
3. **Rule-by-Rule Lowering Table:**

| Alethe Rule (`cvc5` / `carcara`) | Exact `GFC1 v2` Lowering | Notes |
|---|---|---|
| `(assume h_i φ)` | `0x01 Input(vc_clause_idx)` | Matches canonical clause index in `ExtractVC`; Tseitin defs lowered via `0x02 Rup` |
| `resolution`, `th_resolution`, `rup`, `and_elim`, `or_pos`, `ite_elim`, `equiv_pos*` | `0x02 Rup(hints)` | Each propositional/Clausal step lowers to 1 `0x02 Rup` step whose `hints` list the premise `step_id`s in reverse-propagation order |
| `bv_bitblast` + SAT refutation (`QF_BV`) | `0x02 Rup` over `0x09 BvBit` wires | Bit-blaster Tseitin gate clauses are emitted as `0x01`/`0x02` chains over `BvBit(x, k)` Boolean leaves; final conflict is pure `0x02 Rup` (**+0 BV opcodes** in Wall 2) |
| `refl`, `symm`, `trans`, `cong` | `0x03 EqChain(edges)` | Coalesces consecutive equality chains into a single `EqChain` step |
| `adt_injectivity` / `dt_split` | `0x04 AdtInj` / `0x10 OptExhaust` | Direct 1-to-1 lowering |
| `adt_distinct` | `0x05 AdtDisj` | Direct 1-to-1 lowering |
| `la_generic`, `lia_generic` (`QF_LIA`) | `0x06 Farkas(I256)` | **Exact Rational $\to$ `I256` LCM Clearing:** Given rational multipliers $q_i = p_i / d_i > 0$ from `la_generic`, compute $L = \text{lcm}(d_1, \dots, d_m)$ in Wall 1's unbounded `BigInt`, set integer weights $w_i = p_i \cdot (L / d_i) > 0$, divide all $w_i$ by $g = \gcd(w_1, \dots, w_m)$, and verify every $w_i$ and every intermediate sum fits in checked `I256` (if `I256` would overflow, escalate to `0x0A PolyCone` with `BigInt` degree-1 witness!). |
| `la_totality` / `lia_tighten` (branch-and-bound split) | `0x06 Farkas` + `0x02 Rup` | Integer tightening $c \cdot x \le k \implies x \le \lfloor k/c \rfloor$ lowers to `0x08 EuclidScale` (with `Floor`) + `0x06 Farkas`; B&B case splits $(x \le m) \lor (x \ge m+1)$ are tautological integer dichotomies discharged by `0x06 Farkas` ($\lambda_1 = 1, \lambda_2 = 1 \implies 0 \le -1$) + `0x02 Rup`. |
| `Tier 1 SPFA Negative Cycle` | `0x06 Farkas` ($\lambda_i = 1$) | Unit-weight `I256` multipliers `w_i = 1` directly sum to $0 \le \sum c_i < 0$. |

4. **Dead-Step Pruning & Dense Topological Renumbering:** Perform a backward reachability mark from the final $\bot$ step, discard all unused steps/clauses/terms, renumber surviving terms, clauses, and steps densely from `0`, and set `root_id = step_count - 1`.

---

### 2.3 `z3` Spacer CHC Inductive Invariants $\longrightarrow$ 4 Ground Hoare VCs (Proof Erasure)

Wall 2 has **zero CHC / Horn-clause solver or PDR checker**. When Engine 2 (`z3` Spacer CHC) synthesizes an inductive invariant $\hat{I}(s)$ for a `design` state machine or `BoundedFold` loop:

1. **Candidate Extraction & Trace Erasure:** Wall 1 parses Spacer's model `(define-fun Inv ((s State)) Bool <expr>)` into a pure quantifier-free `SpecExpr` $\hat{I}(s)$ over `M0-ANF` terms and **immediately discards Spacer's entire PDR/IC3 refutation trace**.
2. **4-VC Ground Decomposition:** Wall 1 generates **4 independent ground Hoare Verification Conditions** (and binds $\hat{I}$'s canonical hash into `spec_sha256` / `0x0001 META`):
   - **`VC-1` (Initiation / Base Case):**
     $$\text{Init}(s_0) \;\implies\; \hat{I}(s_0)$$
   - **`VC-2` (Consecution / Inductive Step):**
     $$\hat{I}(s) \;\land\; \text{Guard}(s, e, \text{ctx}) \;\land\; \text{Step}_{M_0}(s, e, \text{ctx}, s') \;\implies\; \hat{I}(s')$$
   - **`VC-3` (Safety / Target Property):**
     $$\hat{I}(s) \;\land\; \text{ExitOrPerpetual}(s) \;\implies\; P_{\text{safety}}(s)$$
   - **`VC-4` (Frame / Working-Set Disjointness for `step_slice` & Stage 0 Frame Laws):**
     $$\hat{I}(s) \;\land\; \text{SortedDistinctKeys}(W) \;\land\; \text{StepSlice}_{M_0}(W, e, \text{ctx}, W') \;\implies\; \forall k \notin W.\; \text{get}(s', k) = \text{get}(s, k)$$
     *(Instantiated ground-wise over a fresh Skolem key $k_0 \notin W$ using `0x13 MapRoW` / `0x14 MapDel` / `0x15 MapDelta`, guaranteeing zero quantifiers reach Wall 2 and closing multi-key aliasing attacks on `WorkingSet<K, V, W>`.)*
3. **Ground Discharge:** Each of `VC-1..VC-4` is independently proved by Engine 1 (`cvc5`/`carcara`) or Engine 3 (`PolyCone`/`IntervalCert`) into closed `GFC1 v2` certificates using only `0x01..0x0B` and `0x10..0x19`, and fused into a single `GFC1 v2` bundle (or 4 indexed sub-VCs bound to `vc_sha256`).

---

### 2.4 `PolyCone` SOS Witnesses (`0x0A`) & `IntervalCert` Enclosures (`0x0B`)

#### A. `PolyCone` (`0x0A`) Exact Rational Projection & Integer Rounding Pipeline
Untrusted SDP solvers (used for AMM $x \cdot y \ge k$, bonding curves, and quadratic risk invariants) produce floating-point PSD Gram matrices $Q_{\text{f64}} \succeq 0$ with $10^{-11}$ numerical drift. **Wall 2 has zero floating-point operations** and rejects any residual $\neq 0$. Wall 1 bridges this gap via **Exact Rational Projection**:
1. **Eigen-Floor & Perturbation:** Shift $Q_{\text{f64}}$ strictly interior to the PSD cone ($Q' = Q_{\text{f64}} + \varepsilon I$) and compute an exact rational Cholesky/LDL$^T$ factorization $Q_{\text{rat}} = \sum_i r_i q_i(x)^2$ with $r_i \in \mathbb{Q}_{>0}$ and $q_i \in \mathbb{Q}[x]$.
2. **Exact Affine Residual Projection:** Compute the exact polynomial residual $R(x) = \left(\sum r_i q_i^2 + \sum \lambda_j \prod g_m + \sum \mu_k h_k + c_0\right) \in \mathbb{Q}[x]$. Solve the exact rational linear system over the Gram basis to absorb $R(x)$ into $Q_{\text{rat}}$ while preserving $Q_{\text{rat}} \succ 0$ (verified by Sylvester's exact rational leading principal minors).
3. **Exact LCM Integer Scaling:** Multiply the entire identity by the exact LCM $L$ of all denominators so that $c_0 \in \mathbb{Z}_{>0}$, every $c_i \in \mathbb{Z}_{\ge 0}$, and every polynomial coefficient in $q_i, \lambda_j, \mu_k$ is an exact `BigInt`.
4. **Wall 1 Pre-Check & Emit:** Verify $\sum c_i q_i^2 + \sum \lambda_j \prod g_m + \sum \mu_k h_k + c_0 \equiv 0$ in exact `BigInt`, sort all monomials in graded reverse lexicographic order, intern them as `0x0E PolyExpr` terms, and emit a single `0x0A PolyCone` step. If exact projection fails, Wall 1 never emits a fake witness — it falls back to `0x0B IntervalCert` or fails closed (`E-VER-TIMEOUT-UNRESCUED`).

#### B. `IntervalCert` (`0x0B`) Exact `BigRat` Subdivision Pipeline
For non-SOS transcendental/rational bounds and `std.simd` $\le 1\text{ ULP}$ proofs:
1. Wall 1 runs adaptive branch-and-bound over the initial domain box $B_{\text{root}}$, choosing dyadic rational split planes ($p = m / 2^k$, compact `BigRat` numerators/denominators) along the widest/most-sensitive axis.
2. At each leaf box $B_\ell$, Wall 1 evaluates exact `BigRat` interval, affine, or degree-2 Taylor enclosure until `hi_eval < 0` (proving infeasibility of $\neg \text{VC}$ on $B_\ell$).
3. Wall 1 serializes the resulting binary tree in **flat post-order** (children strictly precede parents: `left_idx < idx`, `right_idx < idx`) into a single `0x0B IntervalCert` step.

---

### 2.5 `0x08 EuclidScale` Exact `I256` Translation

Every `Decimal<S>` multiplication/division (`mul_quantize`, `div_quantize`) and `Money<C>` currency conversion (`std.money.convert` with `FxQuote<Src, Dst>`) lowers in `M0-ANF` to an exact `I256` intermediate product $P = a \cdot b$ divided by positive scale divisor $d > 0$ under deterministic rounding mode $m \in \{\text{Trunc}, \text{Floor}, \text{Ceil}, \text{HalfEven}\}$.
- Wall 1 emits an `0x08 EuclidScale(a, b, d, q, r, m)` step asserting:
  1. $a \cdot b = q \cdot d + r$ (exact `I256` identity)
  2. Mode-specific remainder bounds:
     - `Trunc`: $(a \cdot b \ge 0 \implies 0 \le r < d) \land (a \cdot b < 0 \implies -d < r \le 0)$
     - `Floor`: $0 \le r < d$
     - `Ceil`: $-d < r \le 0$
     - `HalfEven`: $|2r| \le d \land (|2r| = d \implies q \equiv 0 \pmod 2)$
- Subsequent linear inequalities on $q$ (e.g., conservation tolerance or `i128` range check) are discharged by `0x06 Farkas` + `0x02 Rup`.

---

### 2.6 `SelfComp` ($k$-Way Hyperproperties) & `WF1Rank` (Liveness/Ranking) Translation

Both engines use **Proof Erasure** to achieve **+0 new Wall 2 opcodes**:

1. **$k$-Way Self-Composition (`vc_kind = 0x06 SelfComp`):**
   - For `idempotent` ($2\times$), CALM `monotone` ($2\times$), `commutative` ($2\times$), Mode 3 TINI `non_interfering` ($2\times$), `associative` ($3\times$), and Diamond Confluence ($4\times$), Wall 1 constructs the canonical $\alpha$-renamed $k$-copy product program $\text{SelfComp}_k(M_0)$ by suffixing every SSA variable $v$ in copy $j \in \{0, \dots, k-1\}$ with deterministic canonical tag `v#copy_j`.
   - Wall 2's `ExtractVC` mirrors this exact deterministic $\alpha$-renaming when `META.vc_kind == 0x06 SelfComp`, so `vc_sha256` binds the product VC identically on both walls. Wall 1 discharges the product VC via `0x01..0x0B` / `0x10..0x19`.
2. **`WF1` Liveness & Ranking (`vc_kind = 0x05 WF1Rank`):**
   - For `eventually P within D by rank(r(s))` and Timed MPST `after(d)` obligations, Wall 1 decomposes the liveness proof into **5 ground VCs** (`VC-L1..VC-L5`):
     - `VC-L1` (Well-Foundedness): $\hat{I}(s) \land \neg P(s) \implies r(s) \ge 0$
     - `VC-L2` (Helpful Progress): $\hat{I}(s) \land \neg P(s) \land \text{HelpfulStep}(s, e, s') \implies r(s') \le r(s) - 1$
     - `VC-L3` (Stuttering Non-Increase): $\hat{I}(s) \land \neg P(s) \land \text{OtherStep}(s, e, s') \implies r(s') \le r(s)$
     - `VC-L4` (Deadline / `after(d)` Bound): $\hat{I}(s) \land \neg P(s) \implies r(s) \cdot \Delta_{\text{step}} \le D_{\text{rem}}(s)$
     - `VC-L5` (Enabledness / Deadlock Freedom): $\hat{I}(s) \land \neg P(s) \implies \text{HelpfulEnabled}(s)$
   - Wall 2's `ExtractVC` generates the exact same 5 ground VCs when `META.vc_kind == 0x05 WF1Rank`; Wall 1 discharges all 5 using `0x01..0x0A` and `0x10..0x19`.

---

### 2.7 AI CEGIS Ghost Lemmas $\longrightarrow$ Closed `GFC1 v2` Cut-Elimination (`0x02 Rup`)

When Engine 1/2/3 times out on a complex inductive or algebraic VC, Wall 1's AI CEGIS synthesizer may propose a candidate ghost lemma $L_k$ (a pure `M0-ANF` Boolean expression). **AI provenance is strictly untrusted and `spec_immutable: true` is enforced:**
1. **AST Immutability:** `L_k` can NEVER modify `M0-ANF`, `Spec`, `m0_anf_sha256`, or `spec_sha256`.
2. **Two-Branch Discharge:**
   - **Sub-VC A (Lemma Validity):** Prove $\Gamma \land \neg L_k \vdash \bot$ into closed `GFC1 v2` DAG $D_A$. Re-interpret the refutation by dropping the assumption $\neg L_k$ to obtain a valid derivation of the unit clause $(L_k)$ from $\Gamma$.
   - **Sub-VC B (Goal Modulo Lemma):** Prove $\Gamma \land L_k \land \neg G \vdash \bot$ into closed `GFC1 v2` DAG $D_B$, yielding a valid derivation of $(\neg L_k)$ from $\Gamma \land \neg G$.
3. **Cut-Elimination & Provenance Stripping:** Merge $D_A$ and $D_B$ into a single hash-consed `TermArena`, strip all AI prompt/model metadata, and append **one final `0x02 Rup` step** with `hints = [step_of(L_k), step_of(not_L_k)]` deriving $\bot$. Wall 2 verifies the fused DAG identically to a human-written proof with **+0 trust axioms**.

---

## 3. Wall 2 Linear-Time Iterative Verifier State Machine (`gift-verifier`)

### 3.1 TCB Governance & Dependency Quarantine

Wall 2 (`gift-verifier`) operates under **hard constitutional quarantine** (Doc 04, Law 12):
- **Closed Crate Closure:** `{syn, sha2}` ONLY (verified against `Cargo.lock` by `tcb_audit.rs` on every commit). Zero `blake3`, zero `serde`, zero `num-bigint`, zero `carcara`, zero `z3`/`cvc5`, zero `std::fs`/`std::net`/threads/clocks.
- **Safety & Determinism Lints:** `#![forbid(unsafe_code)]`, `#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects, clippy::unwrap_used, clippy::expect_used, clippy::panic)]`. All slice accesses use `.get(lo..hi)` and `checked_add`/`checked_mul`.
- **Zero Arbitrary LOC Caps (Law 9):** Clean modular architecture (`wire.rs`, `ast_bind.rs`, `dag.rs`, `check_core.rs`, `check_arith.rs`, `check_coll.rs`, `witness.rs`, `bigint.rs`, `bigrat.rs`) governed strictly by complexity, stack bounds, and 100% red-team + `bolero` zero-panic fuzzing.
- **Pure Slice Entrypoint:**
  `verify_bundle(rust0_src: &str, gfc1_bytes: &[u8], mode: VerifyMode) -> Result<VerifiedReceipt, TcbReject>`
  where `VerifyMode ∈ { DevAllowHoles, Strict, Release }`.

---

### 3.2 Exact 8-Phase Non-Recursive Iterative State Machine

Wall 2 executes a strictly linear, deterministic 8-phase state machine with **zero recursion** in any phase:

```text
  [S0: Envelope & SHA-256] ──► [S1: Section Dir & Zero-Slack] ──► [S2: syn AST & VC Bind]
                                                                            │
  [S5: Iterative Step Loop] ◄── [S4: Clause Pool Load] ◄── [S3: Term DAG Load (topo)]
              │
              ▼
  [S6: Root == EmptyClause] ──► [S7: Witness Eval & Stack Audit] ──► VerifiedReceipt
```

#### Formal State-Machine Specification (Pure Abstract Pseudocode)

```text
STATE_MACHINE verify_bundle(rust0_src, gfc1_bytes, mode):

  // ── PHASE S0: Envelope Bounds & Streaming SHA-256 Integrity ─────────────
  REQUIRE 112 <= len(gfc1_bytes) <= MAX_GFC1_BYTES (16 MiB)
  hdr := parse_80B_header_le(gfc1_bytes[0..80])
  REQUIRE hdr.magic == b"GFC1" AND hdr.version == 2 AND hdr.reserved == 0
  REQUIRE hdr.total_len == len(gfc1_bytes)
  REQUIRE (hdr.flags & 0xFFF0) == 0                              // reserved bits zero
  REQUIRE (hdr.flags & FLAG_HAS_M0ANF_BINDING) != 0
  REQUIRE (hdr.flags & FLAG_HAS_EVIDENCE_META) != 0
  IF mode IN {Strict, Release} AND (hdr.flags & FLAG_ALLOW_DEV_HOLES) != 0:
      REJECT E-VER-WALL2-DEVHOLE-BANNED
  expected_sha := SHA256_framed("GIFT:GFC1:FILE:V2\0", [0x01: gfc1_bytes[0 .. total_len-32]])
  REQUIRE ct_eq(expected_sha, gfc1_bytes[total_len-32 .. total_len])

  // ── PHASE S1: Section Directory & Zero-Slack Contiguity ────────────────
  REQUIRE 4 <= hdr.section_count <= 5
  expected_off := 80 + 16 * hdr.section_count
  prev_tag := 0
  FOR i IN 0 .. hdr.section_count:
      dir[i] := parse_16B_dir_entry(gfc1_bytes[80 + 16*i .. 96 + 16*i])
      REQUIRE dir[i].section_flags == 0
      REQUIRE dir[i].section_tag > prev_tag                      // strictly ascending
      REQUIRE dir[i].offset == expected_off                      // zero slack
      expected_off := checked_add(expected_off, dir[i].length)
      prev_tag := dir[i].section_tag
  REQUIRE expected_off == hdr.total_len - 32                     // zero trailing gap
  REQUIRE has_witness_section == ((hdr.flags & FLAG_HAS_WITNESS) != 0)

  // ── PHASE S2: Independent `syn` AST Audit, Meta & VC Binding ───────────
  meta := parse_meta_section(section_slice(0x0001 META))         // checks remaining == 0
  REQUIRE meta.node_count == checked_add(dir[TERMS].entry_count,
                                         dir[CLAUSES].entry_count,
                                         dir[STEPS].entry_count)
  REQUIRE dir[STEPS].entry_count >= 1
  REQUIRE meta.root_id == dir[STEPS].entry_count - 1
  IF mode IN {Strict, Release}:
      REQUIRE meta.evidence_tier == 0x01 (Proven)
      FOR dep IN meta.deps:
          REQUIRE dep.dep_tier == 0x01 (Proven)                  // Law 13 no-downgrade

  ast := syn::parse_file(rust0_src)
  audit_zone_a_hygiene_iterative(ast)                            // bans unsafe, alloc, loops,
                                                                 // recursion, decide_halt
  (calc_fn_sha, calc_m0_sha, calc_spec_sha, calc_vc_sha, vc_cnf, pred_ast_opt) :=
      extract_vc_deterministic_iterative(ast, meta.vc_kind)
  REQUIRE calc_fn_sha   == hdr.ast_fn_sha256
  REQUIRE calc_m0_sha   == meta.m0_anf_sha256
  REQUIRE calc_spec_sha == meta.spec_sha256
  REQUIRE calc_vc_sha   == hdr.vc_sha256

  // ── PHASE S3: Topological Term DAG Linear Load (Zero Recursion) ────────
  (sym_table, term_count) := init_terms(section_slice(0x0002 TERMS))
  REQUIRE term_count <= MAX_TERMS
  terms := prealloc_capped(term_count, MIN_TERM_BYTES)
  sorts := prealloc_capped(term_count, 1)
  FOR i IN 0 .. term_count:
      t := decode_next_term(cursor, sym_table)
      FOR child_id IN t.children():
          REQUIRE child_id < i                                   // strict topological DAG!
      sorts[i] := check_and_infer_sort(t, sorts)                 // O(arity) static sort check
      terms[i] := t
  REQUIRE cursor.remaining() == 0

  // ── PHASE S4: Canonical Clause Pool Linear Load ────────────────────────
  clause_count := dir[CLAUSES].entry_count
  REQUIRE clause_count <= MAX_CLAUSES
  clauses := prealloc_capped(clause_count, MIN_CLAUSE_BYTES)
  FOR c IN 0 .. clause_count:
      lit_cnt := read_canonical_uleb128(cursor)
      REQUIRE lit_cnt <= MAX_LITS_PER_CLAUSE
      prev_lit := NONE
      FOR j IN 0 .. lit_cnt:
          lit := read_canonical_uleb128(cursor)
          REQUIRE (lit >> 1) < term_count AND sorts[lit >> 1] == Sort::Bool
          IF prev_lit IS SOME(p): REQUIRE lit > p                // strictly ascending
          prev_lit := SOME(lit)
      clauses[c] := slice_view(lits)
  REQUIRE cursor.remaining() == 0

  // ── PHASE S5: Linear-Time Iterative Step Verification Loop ─────────────
  step_count := dir[STEPS].entry_count
  REQUIRE step_count <= MAX_PROOF_STEPS
  derived := prealloc_capped(step_count, 4)                      // step_id -> clause_id
  // Epoch-stamped RUP assignment table: O(|V_terms|) memory, O(1) reset per step!
  rup_epoch := 0u64
  lit_mark  := vec![0u64; 2 * term_count]                        // lit_mark[l] == rup_epoch => l is FALSE

  FOR s IN 0 .. step_count:
      (opcode, out_cid, payload_len) := read_9B_step_header(cursor)
      REQUIRE out_cid < clause_count
      sub_cursor := cursor.take_exact_slice(payload_len)
      C_out := clauses[out_cid]

      MATCH opcode:
        0x01 (Input)       => check_input(sub_cursor, C_out, vc_cnf)
        0x02 (Rup)         => check_rup_epoch(sub_cursor, C_out, derived, clauses, &mut rup_epoch, &mut lit_mark, s)
        0x03 (EqChain)     => check_eq_chain_iterative(sub_cursor, C_out, terms)
        0x04 (AdtInj)      => check_adt_inj(sub_cursor, C_out, terms)
        0x05 (AdtDisj)     => check_adt_disj(sub_cursor, C_out, terms)
        0x06 (Farkas)      => check_farkas_i256(sub_cursor, C_out, terms)
        0x07 (SliceLen)    => check_slice_len(sub_cursor, C_out, terms)
        0x08 (EuclidScale) => check_euclid_scale_i256(sub_cursor, C_out, terms)
        0x09 (NonNegMul)   => check_nonneg_mul(sub_cursor, C_out, terms)
        0x0A (PolyCone)    => check_poly_cone_bigint(sub_cursor, C_out, terms)
        0x0B (IntervalCert)=> check_interval_cert_bigrat_iterative(sub_cursor, C_out, terms)
        0x10..0x19         => check_collection_or_undo_axiom(opcode, sub_cursor, C_out, terms)
        0xFF (DevHole)     => IF mode != DevAllowHoles { REJECT E-VER-WALL2-DEVHOLE-BANNED }
                              ELSE { parse_dev_hole_payload(sub_cursor) }
        _                  => REJECT E-TCB-UNKNOWN-OPCODE

      REQUIRE sub_cursor.remaining() == 0                        // zero slack in step payload
      derived[s] := out_cid
  REQUIRE cursor.remaining() == 0

  // ── PHASE S6: Root Closure Verification ────────────────────────────────
  REQUIRE clauses[derived[meta.root_id]].lit_count == 0          // derives empty clause ⊥

  // ── PHASE S7: AntiTautologyWitness & Target Stack Bound Audit ──────────
  IF (hdr.flags & FLAG_HAS_WITNESS) != 0 OR meta.vc_kind == 0x04 (VerifyIngress):
      REQUIRE pred_ast_opt IS SOME(pred_ast)
      w := parse_witness_section(section_slice(0x0005 WITNESS))
      REQUIRE w.pred_ast_sha256 == SHA256_framed("GIFT:PRED:V1\0", [pred_ast])
      REQUIRE eval_pred_iterative(pred_ast, w.sat_model)   == Ok(true)
      REQUIRE eval_pred_iterative(pred_ast, w.unsat_model) == Ok(false)

  REQUIRE static_stack_upper_bound(ast) <= target.thread_stack_bytes / 4

  RETURN Ok(VerifiedReceipt { hdr.ast_fn_sha256, hdr.vc_sha256, meta.evidence_tier })
```

#### Epoch-Stamped `0x02 Rup` Checker (Guaranteed $O(|C_{\text{out}}| + \sum_{h \in \text{hints}} |C_h|)$ per Step, Zero Heap Allocation)

```text
FUNCTION check_rup_epoch(sub_cursor, C_out, derived, clauses, rup_epoch, lit_mark, cur_step):
  rup_epoch := checked_add(rup_epoch, 1)                         // O(1) logical clear of entire array!
  FOR lit IN C_out:
      lit_mark[lit] := rup_epoch                                 // assume ¬C_out => every lit in C_out is FALSE
  hint_cnt := read_canonical_uleb128(sub_cursor)
  REQUIRE 1 <= hint_cnt <= MAX_HINTS_PER_STEP
  conflict_found := false
  FOR k IN 0 .. hint_cnt:
      h_step := read_canonical_uleb128(sub_cursor)
      REQUIRE h_step < cur_step                                  // strict backward DAG edge
      C_h := clauses[derived[h_step]]
      unassigned_cnt := 0
      unit_lit := 0
      FOR l IN C_h:
          IF lit_mark[l ^ 1] == rup_epoch:                       // l is already TRUE => clause satisfied
              REJECT E-TCB-RUP-REDUNDANT-HINT
          IF lit_mark[l] != rup_epoch:                           // l is NOT falsified
              unassigned_cnt += 1
              unit_lit := l
              IF unassigned_cnt > 1: REJECT E-TCB-RUP-NOT-UNIT
      IF unassigned_cnt == 0:
          conflict_found := true                                 // all literals in C_h are FALSE => ⊥!
          REQUIRE k == hint_cnt - 1                              // no trailing unused hints
      ELSE:
          lit_mark[unit_lit ^ 1] := rup_epoch                    // unit-propagate unit_lit = TRUE (¬unit_lit = FALSE)
  REQUIRE conflict_found
```

---

### 3.3 Formal Complexity, Memory & Stack-Safety Guarantees

Let $|V| = \text{term\_count} + \text{clause\_count} + \text{step\_count}$ and $|E|$ be the total number of DAG edges (term children + clause literals + step hint/premise references).

1. **Theorem 1 — Linear Time Complexity ($O(|V| + |E|)$):**
   - **Phases S0–S1:** $O(\text{total\_len})$ single-pass SHA-256 + $O(S)$ directory check.
   - **Phases S3–S4:** Every term child and clause literal is read and checked exactly once: $O(|V_{\text{terms}}| + |E_{\text{terms}}| + |V_{\text{clauses}}| + |E_{\text{clauses}}|)$.
   - **Phase S5 (Core, `Rup`, `EqChain`, `Adt*`, `Farkas`, `SliceLen`, `EuclidScale`, `NonNegMul`, `0x10..0x19`):** Because `lit_mark` uses `u64` epoch stamping (`rup_epoch += 1`), clearing assignments takes $O(1)$ per step rather than $O(|V_{\text{terms}}|)$. Each step visits only its own output clause and explicit hints/premises, yielding strict **$O(|V| + |E|)$ total time**.
   - **Nonlinear Opcodes (`0x0A PolyCone`, `0x0B IntervalCert`):** `0x0A PolyCone` expands sparse products and merges sorted monomials in $O(M \log M)$ `BigInt` ops (bounded by `MAX_BIGINT_LIMBS = 128` and wire size); `0x0B IntervalCert` evaluates its post-order binary tree in $O(L \cdot |e|)$ `BigRat` ops with zero backtracking.
2. **Theorem 2 — Linear Memory Complexity ($O(|V|)$) & Zero OOM:**
   - All arenas (`terms`, `sorts`, `clauses`, `derived`, `lit_mark`) are flat vectors sized strictly to `O(|V|)` and gated by `min(count, PREALLOC_CAP, remaining / MIN_ELEM_BYTES)`. With `MAX_GFC1_BYTES = 16 MiB`, peak Wall 2 RSS is deterministically bounded (typically `< 64 MiB` worst-case on a full 16 MiB proof).
3. **Theorem 3 — Zero Stack Overflow ($O(1)$ Call Depth):**
   - Because `0x0002 TERMS`, `0x0004 STEPS`, and `0x0B IntervalCert` nodes are stored in strict topological / post-order arrays (`child < idx`), Wall 2 contains **zero recursive functions** in parsing, term typing, proof checking, or `PredAst` evaluation (which uses an explicit heap `Vec<EvalFrame>` bounded by AST node count). Call stack depth is strictly constant ($\le 12$ frames).

---

### 3.4 Adversarial Red-Team Rejection Matrix (100% Rejection CI Gate)

| # | Adversarial Attack Vector (Malicious Wall 1 / Tampered File) | Wall 2 Defense Phase | Deterministic Rejection Code |
|---|---|---|---|
| **A1** | Valid proof for a *different* or weakened function/spec (`m0_anf_sha256` or `spec_sha256` mismatch) | S2 (`IndependentAstAndVcBind`) | `E-VER-WALL2-HASH-MISMATCH` |
| **A2** | Cyclic term DAG (`child_id >= i`) or forward step reference (`h_step >= cur_step`) | S3 / S5 (`TopologicalCheck`) | `E-TCB-NON-TOPO-INDEX` |
| **A3** | Non-minimal overlong ULEB128/SLEB128 or non-zero reserved flags/trailing slack bytes | S0 / S1 / S3–S5 | `E-TCB-NONCANONICAL-WIRE` |
| **A4** | `0x06 Farkas` with `I256` wraparound or negative multiplier $w_i \le 0$ | S5 (`check_farkas_i256`) | `E-TCB-FARKAS-OVERFLOW` / `E-TCB-FARKAS-SIGN` |
| **A5** | `0x0A PolyCone` with $10^{-11}$ SDP float drift (non-zero monomial residual) | S5 (`check_poly_cone_bigint`) | `E-TCB-POLYCONE-RESIDUAL` |
| **A6** | `0x0B IntervalCert` with $10^{-18}$ gap between adjacent split boxes | S5 (`check_interval_cert_bigrat`) | `E-TCB-INTERVAL-GAP` |
| **A7** | `0xFF DevHole` smuggled into `--strict` or `--release` build | S0 / S5 (`ModeGate`) | `E-VER-WALL2-DEVHOLE-BANNED` |
| **A8** | `Evidence::Proven` proof importing an `Evidence::Dst` or `Evidence::Trust` dependency | S2 (`Law13DepCheck`) | `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` |
| **A9** | Vacuous `verify()` ingress predicate (`false ==> P`) or missing `0x0005 WITNESS` | S7 (`WitnessAudit`) | `E-VER-WALL2-VACUOUS-PRED` |
| **A10** | Zip-bomb count spoof (`term_count = 0xFFFF_FFFF` in a 200-byte payload) | S3 (`InfoTheoreticPrealloc`) | `E-TCB-LIMIT-EXCEEDED` |

---

## 4. `GFTPC001` Proof-Cache Tamper-Resistance & Invalidation

### 4.1 Non-TCB Architectural Boundary (BLAKE3 Only)

`.gift_cache/proofs.bin` (`GFTPC001`) is a **Wall 1 performance cache ONLY**:
- **Cryptographic Separation:** Uses **BLAKE3 exclusively** (never SHA-256), with normalized domain tags `GIFT:PCACHE:{KEY,HDR,REC}:V1\0`.
- **Zero Wall 2 Coupling:** Wall 2 (`gift-verifier`) has **zero filesystem I/O**, **zero `blake3` dependency**, and **never reads `.gift_cache/proofs.bin`**.
- **Zero `decide`-Hole Persistence:** `VerifiedModuloDecide` results are strictly RAM-only and are **never** written to `GFTPC001`.

### 4.2 Byte-Exact `GFTPC001` Wire Layout

#### 64-Byte `ProofCacheHeader` (`offset 0x00..0x3F`)

| Byte Offset | Size | Field | Type | Invalidation / Integrity Rule |
|---|---|---|---|---|
| `0x00..0x07` | 8 B | `magic` | `[u8; 8]` | Must equal `b"GFTPC001"` |
| `0x08..0x09` | 2 B | `cache_schema_ver` | `u16` LE | Current `1`; any mismatch atomically wipes & rebuilds cache |
| `0x0A..0x0B` | 2 B | `gfc1_schema_ver` | `u16` LE | Current `2` (`GFC1 v2`); any mismatch atomically wipes cache |
| `0x0C..0x0F` | 4 B | `flags` | `u32` LE | Reserved (`0`) |
| `0x10..0x17` | 8 B | `toolchain_semver_hash` | `[u8; 8]` | Truncated BLAKE3 of `giftc` version + lowering epoch |
| `0x18..0x1F` | 8 B | `solver_fingerprint` | `[u8; 8]` | Truncated BLAKE3 of `(cvc5_ver, carcara_ver, z3_ver)` |
| `0x20..0x3F` | 32 B | `header_blake3` | `[u8; 32]` | BLAKE3 under `"GIFT:PCACHE:HDR:V1\0"` over bytes `0x00..0x1F` |

#### Variable-Length Cache Record Framing (`offset 0x40..EOF`)

| Rel. Offset | Size | Field | Type | Integrity Rule |
|---|---|---|---|---|
| `+0x00..+0x1F` | 32 B | `cache_key` | `[u8; 32]` | Exact BLAKE3 key derived per §4.3 |
| `+0x20` | 1 B | `engine_profile` | `u8` | `0x01 = LspFast`, `0x02 = CliDefault`, `0x03 = StrictRelease` |
| `+0x21..+0x23` | 3 B | `reserved` | `[u8; 3]` | Must be `[0, 0, 0]` |
| `+0x24..+0x27` | 4 B | `payload_len` | `u32` LE | `<= MAX_GFC1_BYTES (16 MiB)` |
| `+0x28..` | `payload_len` B | `gfc1_blob` | `[u8; payload_len]` | Complete `GFC1 v2` certificate bytes |
| *(trailer)* | 32 B | `record_blake3` | `[u8; 32]` | BLAKE3 under `"GIFT:PCACHE:REC:V1\0"` over all preceding bytes of this record |

---

### 4.3 Exact BLAKE3 Cache Key Derivation & Profile Monotonicity

Every cache entry is keyed by a 32-byte BLAKE3 digest under prefix-free injective framing $\mathcal{E}$:

$$\text{cache\_key} \;=\; \text{BLAKE3}\!\Big(\mathcal{E}\big(\text{"GIFT:PCACHE:KEY:V1\textbackslash 0"},\; [\text{0x01}: \text{m0\_anf\_hash},\; \text{0x02}: \text{spec\_hash},\; \text{0x03}: \text{u16\_le}(\text{gfc1\_schema\_ver}),\; \text{0x04}: \text{u8}(\text{engine\_profile}),\; \text{0x05}: \text{u32\_le}(\text{lowering\_epoch}),\; \text{0x06}: \text{solver\_fingerprint},\; \text{0x07}: \text{rlimit\_timeout\_tuple},\; \text{0x08}: \text{sorted\_callee\_spec\_summary\_hashes}]\big)\Big)$$

- **Zero Stale Hits:** Any edit to `M0-ANF`, `Spec`, any transitive callee's `.gift_iface` `SpecSummaryHash`, `gfc1_schema_ver`, `lowering_epoch`, or solver versions changes `cache_key` deterministically (zero heuristic mtime checks).
- **One-Way Profile Dominance (`LspFast < CliDefault < StrictRelease`):** Wall 1 checks `StrictRelease` keys first when running under `LspFast` or `CliDefault` (a `StrictRelease` proof certificate strictly dominates lower profiles and may be reused). The reverse is **strictly forbidden**: a `LspFast` or `CliDefault` entry (which may contain `0xFF DevHole` or shorter budgets) can **never** satisfy a `StrictRelease` lookup.

---

### 4.4 Atomic Persistence, Tamper Recovery & Mandatory Wall 2 Re-Check

1. **Atomic Crash-Safe Writes:** Updates write to `.gift_cache/proofs.bin.tmp.<pid>`, call `fsync(fd)`, atomically `rename()` over `.gift_cache/proofs.bin`, and `fsync(.gift_cache)`. Partial writes or power loss can never corrupt an existing cache file.
2. **Tamper / Bit-Rot Recovery:** On load, Wall 1 validates `ProofCacheHeader` (`header_blake3`, `cache_schema_ver`, `gfc1_schema_ver`, `toolchain_semver_hash`, `solver_fingerprint`) and every record's `record_blake3`. Any mismatch atomically unlinks and recreates `.gift_cache/proofs.bin` cleanly (never panics, never trusts corrupt bytes).
3. **Mandatory Wall 2 Re-Check Invariant (`--strict` / `--release`):**
   - **Rule:** Under `--strict` and `--release`, a `GFTPC001` cache hit **skips only Wall 1's expensive SMT/CHC/SOS search** — it **NEVER** skips Wall 2 (`gift-verifier`).
   - Wall 1 hands the cached `gfc1_blob` + freshly lowered Rust-0 `core_m0` source to `gift-verifier::verify_bundle(rust0_src, gfc1_blob, mode)`.
   - **Security Consequence (CI Cache-Poisoning Immunity):** Even if an adversary compromises a shared CI cache server and replaces a `GFTPC001` entry with a forged `GFC1 v2` payload *and* recomputes valid BLAKE3 `header_blake3` and `record_blake3` digests, Wall 2 independently verifies `file_sha256`, `ast_fn_sha256`, `m0_anf_sha256`, `spec_sha256`, `vc_sha256`, and every proof step `0x01..0x19` from scratch. The poisoned cache entry is **deterministically rejected** (`E-VER-WALL2-REJECT`), evicted from `GFTPC001`, and triggers a clean Wall 1 re-solve (or hard CI failure under `--no-cache-fallback`).

---

## 5. Constitutional Compliance Matrix (`00_SUPREME_AUDIT_CONSTITUTION.md`)

| Law | Requirement | Compliance Verification |
|---|---|---|
| **L02** | Pure Design Only (Zero Rust Implementation) | **PASS** — Complete byte-exact wire tables, mathematical invariants, and abstract pseudocode only; zero Rust source code emitted. |
| **L09** | Class 1 Hard Laws vs. Class 2 Limits (Zero Arbitrary Wall 2 LOC Caps) | **PASS** — Wire limits (`MAX_GFC1_BYTES = 16 MiB`, `PREALLOC_CAP = 1_024`) are Class 1 DoS/memory-safety laws; zero arbitrary Wall 2 LOC cap. |
| **L11** | Honest Mathematical Boundaries | **PASS** — Uncertifiable `QF_NIA` / undecidable invariants fail closed or require explicit `by dst`/`by trust`; zero proof laundering. |
| **L12** | Wall 2 `{syn, sha2}` Dependency Quarantine | **PASS** — `+0` crates, `+0` opcodes beyond `0x01..0x0B`/`0x10..0x19`, zero floats, zero `blake3`, zero solvers, zero I/O. |
| **L13** | Evidence Lattice Non-Downgrade | **PASS** — `0x0001 META` binds `evidence_tier` and `deps[i].dep_tier`; Wall 2 enforces `Proven` cannot depend on `Dst`/`Trust`. |
| **L14** | Zone A Purity, Totality & Zero-Alloc | **PASS** — Phase S2 independently audits Rust-0 `core_m0` AST for zero `unsafe`, zero `alloc`, zero loops/recursion, zero `decide_halt`. |
| **L20** | Financial & Dimensional Exactness | **PASS** — `0x08 EuclidScale` enforces bit-exact `I256` single-rounding parity across Rust-0 AOT, `GFVM1`, Wall 1 SMT, and Wall 2. |
| **L25** | Zero-Drift SSOT Archive | **PASS** — Section 0 explicitly reconciles `GFC1 v2` header + `META` and canonical `0x01..0x19` + `0xFF` opcodes against Doc 04 and Doc 42. |
