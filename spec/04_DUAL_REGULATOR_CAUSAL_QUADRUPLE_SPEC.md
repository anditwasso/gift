> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md)

# 04 · Dual-Track Regulator, Causal Quadruple Protocol, and AI-Native Observability Specification

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-AI-SPEC-04` |
| **Specification Version** | `Gift Core v1.0` / `gift.causal_quadruple.v1` / `MCP 2.0` |
| **Status** | `Normative / Implementation-Ready` |
| **Scope** | `gift-ir`, `gift-syntax`, `gift-mem`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, `giftc` |
| **Companion Schema** | `spec/causal_quadruple.schema.json` (JSON Schema Draft 2020-12) |
| **Companion LLM Reference** | `llms-spec.txt` (Single-file LLM specification & interaction contract) |
| **Conformance Language** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHALL NOT`, `SHOULD`, `MAY` per [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) |

## 1. Architectural Law: The Dual-Track Regulator & Observability Symmetry

Gift Core v1.0 reconciles two competing engineering objectives—minimal human/AI surface complexity and total compiler transparency—through the **Dual-Track Regulator** architecture:

1. **Production Track (Hard Hiding)**:
   - The surface language remains permanently frozen at 21 keywords (`ALL_KEYWORDS_21`: 17 global, 2 contextual, 2 loop-only), with zero manual bitwidth annotations (`u8`/`u16` narrowing syntax), zero lifetime annotations, zero manual reference-counting or drop annotations, and zero cold/hot section directives.
   - Mechanical systems decisions—Perceus in-place reuse vs. `CowFallback`, `VerifiedRange` integer bitwidth synthesis (`repr_synth`), struct field packing, Pettis-Hansen layout and cold error-path outlining, CALM epoch barriers, and Zone bridges—are synthesized automatically by the mid-IR and direct backends.
   - **Wall-2 TCB Fail-Closed Invariant**: Production release artifacts (`giftc build`, `giftc verify`) `MUST` reject any unresolved `OpCode::DecideHole`, `MUST` enforce the anti-laundering evidence lattice (`Proven > Dst > Trust`), and `MUST` fail-closed on any `forbid_cow_clone` (`never: CowClone`) or budget violation.
   - **Zero-AI-Inside-Compiler Invariant (`zero_ai_inside_compiler = true`)**: Compiler frontends, type/effect/memory analyzers, optimizers, SMT/proof verifiers, and Wall-2 TCB microkernels `MUST NOT` contain neural weights or stochastic samplers. External LLMs and AI agents interact exclusively outside Wall 0 via structured deterministic protocols (`--llm-compact`, MCP 2.0, and `gift.causal_quadruple.v1`).

2. **Observability & Training Track (Full X-Ray)**:
   - **Observability Symmetry Law**: Every decision hidden by the compiler on the Production Track `MUST` be 100% observable, deterministic, and mapped back to exact L0 source byte and UTF-16 spans via `GFTSPAN1` and `GFTDEC01`.
   - **Offline Training Rail**: `giftc inspect --export-causal-quadruple` emits canonical JSONL records conforming to `gift.causal_quadruple.v1`, aligning four compile-time causal layers `(L0 Intent, L1 Mid-IR & Constraints, L2 Proof / MARCO MUS Counterexample, L3 Static Physical Cost Profile)` for deterministic training and compiler-guided synthesis.
   - **Online Interactive Rail**: LSP `textDocument/inlayHint`, MCP 2.0 JSON-RPC tools, and CLI `--llm-compact` project the **exact same compiler facts** (Single Source of Truth), eliminating drift between IDE hints, CLI diagnostics, and offline training corpora. CST substring heuristics `MUST NOT` substitute for real compiler-pass outputs.

```text
                       L0 Gift Source (.gift, 21-word frozen LL(1) surface)
                                                │
                      ┌─────────────────────────┴─────────────────────────┐
                      ▼                                                   ▼
       [Production Track: Hard Hiding]                   [Observability / Training Track: Full X-Ray]
  - Zero manual bitwidth/RC/outline syntax          - GFTSPAN1 byte/UTF-16 spans + GFTDEC01 decisions
  - Automatic Perceus / IntRepr / Outlining         - LSP textDocument/inlayHint (6 projection classes)
  - Wall-2 TCB fail-closed (no DecideHole)          - First-class OpCode::DecideHole + MARCO MUS/MCS
  - Native ELF64/PE64/MachO64/Wasm32/Rust-0         - MCP 2.0 (8 structured tools) + CLI --llm-compact
                                                    - giftc inspect --export-causal-quadruple (JSONL)
```

## 2. Cross-Layer Causal Quadruple Specification (`gift.causal_quadruple.v1`)

### 2.0 Orthogonal Boundary: Compile-Time Causal Quadruple vs. Runtime Provenance Quadruple

To eliminate schema conflation across compiler, MCP, and runtime tools, Gift strictly separates two orthogonal quadruples by lifecycle phase:

| Concept | Canonical Schema ID | Lifecycle Phase | Exact 4-Tuple Partition | Authoritative Owner |
| :--- | :--- | :--- | :--- | :--- |
| **Static Compiler Causal Quadruple** | `gift.causal_quadruple.v1` | Compile-Time (Offline Training + IDE/MCP X-Ray) | `(L0 Intent, L1 Mid-IR & Constraints, L2 Proof / MARCO MUS, L3 Static Physical Cost)` | `spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`, `spec/causal_quadruple.schema.json`, `crates/gift-ir/src/causal_quadruple.rs` |
| **Runtime Audit Provenance Quadruple** | `gift.runtime_provenance.v1` (`GFTREC01`) | Runtime (Flight Recorder + Day-2 SRE Audit) | `(Who: Principal/CapHandle, What: Effect/Outcome4, Why: Contract/CausalParentHash, When: MonotonicSeq + LogicalTick)` | `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`, `crates/gift-ops-core/src/flight_recorder.rs` |

MCP `gift.export_causal_quadruple` and `giftc inspect --export-causal-quadruple` `MUST` emit `gift.causal_quadruple.v1` exclusively and `MUST NOT` substitute ad-hoc `Who/What/Why/When` runtime provenance payloads. Runtime `Who/What/Why/When` provenance belongs strictly to `GFTREC01` flight-recorder traces (`gift-ops replay`).

### 2.1 Atomicity, Determinism, and Content Addressing

1. **Atomic Causal Unit**: Each JSONL line represents one atomic causal unit with `unit_kind` in `{"function", "type_layout", "port_interface", "decide_hole", "contract_obligation"}` and corresponding `l0_intent.ast_kind` in `{"FnDecl", "TypeDecl", "PortDecl", "DecideExpr", "ContractDecl"}`.
2. **Deterministic Serialization**: All serializers (`crates/gift-ir/src/causal_quadruple.rs`, shared by `giftc` and `gift-lsp`) `MUST` serialize object keys in a fixed canonical order (using `BTreeMap` or fixed-field structs; `HashMap` iteration order is strictly prohibited). Repeated runs on identical source and compiler configuration `MUST` produce byte-for-byte identical JSONL.
3. **Deterministic Record Ordering**: Records in a JSONL stream `MUST` be sorted lexicographically by `(module.uri, l0_intent.span_gftspan1.file_id, l0_intent.fn_def_id, l0_intent.span_gftspan1.byte_start, unit_kind)`.
4. **Content-Addressed `quadruple_id`**:
   ```text
   quadruple_id = "sha256:" || lower_hex(SHA256(
       canonical_json({
           "l0_intent": ...,
           "l1_mid_ir_constraints": ...,
           "l2_proof_counterexample": ...,
           "l3_physical_cost_profile": ...
       })
   ))
   ```
5. **Self-Contained vs. Sidecar Provenance**: Every record `MUST` embed self-contained `byte_start`, `byte_end`, `utf16_start`, and `utf16_end` inside `span_gftspan1` so offline training pipelines require zero external file lookups. When `--with-gftspan-sidecar` is enabled, the exporter `MAY` emit a leading metadata line conforming to `$defs/Gftspan1SidecarHeader` (`{"record_type":"gftspan1_header","gftspan1_sha256":"...","span_count":N}`).

### 2.2 Four-Layer Payload Contract

The normative machine-readable schema is frozen in `spec/causal_quadruple.schema.json` (Draft 2020-12, `$id: https://gift-lang.org/schemas/causal_quadruple_v1.json`). Summary of required top-level sections:

| Top-Level Section | Required Fields & Normative Invariants |
| :--- | :--- |
| **Envelope** | `schema_version` (`"gift.causal_quadruple.v1"`), `quadruple_id` (`sha256:<64-hex>`), `toolchain_version` (SemVer), `unit_kind` (`function \| type_layout \| port_interface \| decide_hole \| contract_obligation`), `module` (`name`, `uri`, 64-hex `gfi2_gua_sha256`, 64-hex `gfi2_priv_sha256`, `zone` in `ZoneA \| ZoneB \| ZoneC \| PolyZone`). |
| **`l0_intent`** | `symbol`, `fn_def_id` (`u32`), `span_gftspan1` (`file_id`, `span_id`, `byte_start <= byte_end`, `utf16_start`, `utf16_end`), `ast_kind` (`FnDecl \| TypeDecl \| PortDecl \| DecideExpr \| ContractDecl`), `source_excerpt`, `declared_contracts[]` (`kind` in `always \| keep \| never \| check`, `name`, `expr_src`, `span_id`), `declared_effects[]`, `decide_hint` (`string \| null`). |
| **`l1_mid_ir_constraints`** | `spine_epoch`, `node_count_pre_opt`, `node_count_post_opt`, `block_count`, `opt_deltas` (`ipo_inlined`, `sccp_changes`, `gvn_eliminated`, `egraph_rewrites`, `gcm_hoisted`, `gcm_sunk`, `slp_packs`, `dce_eliminated`), `type_refinements[]` (`node_id`, `span_id`, `surface_type`, `verified_range {min, max, proof_cert_id}`, `synthesized_repr`, `bitwidth_saved_bits`), `perceus_decisions[]` (`node_id`, `span_id`, `opcode` in `DropReuse \| ReuseConstruct \| CowCheck`, `uniqueness` in `Unique \| Shared`, `strategy` in `InPlaceReuse \| CowFallback`, `forbid_cow_clone`, optional `aliasing_span_id`), `constraints_smt[]` (`constraint_id`, `origin_span_id`, `logic`, `formula`). |
| **`l2_proof_counterexample`** | `verdict` (`Proven \| Refuted \| Ambiguous \| FuelExhausted \| Unchecked`), `proof_tier` (`L2_ExportedVC \| L1_Abstract \| None`), `gfc3_cert_sha256` (`64-hex \| null`), `gfc3_bytes`, `vc_sha256` (`64-hex \| null`), `obligations_total`, `obligations_proved`, `decide_resolution` (`hole_id`, `status` in `None \| Unique \| Ambiguous \| Unsat \| FuelExhausted`, `unique_witness_expr`, `ambiguous_witnesses[]`), `marco_mus` (`status` in `NotInvoked \| Complete \| LimitReached \| BudgetExhausted`, `oracle_queries`, `muses[]` with `constraint_ids[]` and `source_spans[]`, `mcses[][]`, `counterexample_model`). |
| **`l3_physical_cost_profile`** | `target` (e.g. `x86_64-linux-elf64`), `irc_regalloc` (`k_regs`, `hit_rate_pct`, `register_assigned`, `total_values`, `spill_slots`, `actual_spills`, `moves_coalesced`), `layout_outlining` (`ordered_blocks`, `hot_fallthroughs`, `cold_blocks_sunk`, `outlined_spans[]` with `block_id`, `category`, `section`, `span_id`), `memory_footprint` (`stack_frame_bytes`, `cps_resumable`, `cps_suspension_points`, `cps_live_fields`, `cps_frame_bytes`, `struct_packing_saved_bytes`, `heap_alloc_sites`, `reuse_sites`, `cow_fallback_sites`), `cost_bounds` (`static_cost_ticks`, `worst_case_fuel`, `calm_epoch_barriers`). |

### 2.3 `giftc inspect --export-causal-quadruple` CLI & 6-Stage Pipeline

`bin/giftc/src/main.rs` extends `Subcommand::Inspect` with the following normative flags:

| Flag | Type / Default | Normative Behavior |
| :--- | :--- | :--- |
| `<file.gift>` | Positional (required) | Entry source file; multi-module graphs are expanded via `ModuleLoader`. |
| `--export-causal-quadruple <path\|->` | Optional path | Streams `gift.causal_quadruple.v1` JSONL to `<path>` or `stdout` (`-`). |
| `--with-proofs` | Bool (default `true` on export) | Runs real VC extraction, `SolverPortfolio`, `Gfc3Emitter`, and `MarcoEnumerator` on UNSAT (replacing any tautological placeholder in `verify_module`). |
| `--strict-span-audit` | Bool (default `false`) | Calls `UpqFunctionArena::verify_span_provenance()` before and after optimization; exits non-zero if any non-synthetic `UpqNode` carries `DebugSpan::DUMMY`. |
| `--with-gftspan-sidecar` | Bool (default `false`) | Prepends a `gftspan1_header` metadata line referencing the encoded `GFTSPAN1` digest and span count. |
| `--target <arch>` | Optional (default `elf64`) | Selects target register budget (`k_regs`) and ABI layout parameters for `l3_physical_cost_profile`. |
| `--llm-compact` | Bool (default `false`) | Emits token-compressed pipe-delimited inspect summary instead of human prose. |
| `--decode-spans <bin\|gftspan>` | Optional path | Decodes and prints the `GFTSPAN1` node-to-source mapping table from a compiled artifact or `.gftspan` sidecar. |

**6-Stage Deterministic Execution Pipeline**:
1. **L0 Capture**: `lex` -> `parse` -> construct `LineIndex` and CST source-slice table.
2. **L1 Lowering & Static Semantics**: `lower_source_file` (preserving `OpCode::DecideHole` and `debug_spans`) -> `check_upq_module` -> `check_upq_function_mem` (emitting structured `Vec<PerceusDecision>` for both hits and fallbacks) -> `check_upq_function_effects`.
3. **L1.5 Optimization & Representation Synthesis**: Snapshot `node_count_pre_opt` -> run `run_supreme_opt_stats` with span provenance audit -> run `derive_verified_ranges` + `repr_synth::synthesize_int_repr` / `synthesize_struct_repr`.
4. **L2 Proof & Hole Solving**: Extract real VCs for every `ContractDef` and `DecideHoleRecord` -> solve via `SolverPortfolio` -> emit `Gfc3` certificates for `Proven` items -> invoke `MarcoEnumerator::enumerate` on UNSAT and map MUS/MCS via `GFTSPAN1`.
5. **L3 Physical Cost Profiling**: Run `allocate_registers_irc`, `plan_pettis_hansen_layout`, `plan_cold_outlining`, `analyze_live_across_yield`, and static `CostTick`/`StackSlot` accounting.
6. **Canonical JSONL Emission**: Sort records deterministically and emit UTF-8 JSONL with `quadruple_id` SHA-256 digests.

## 3. `GFTSPAN1` / `GFTDEC01` Wire Separation & LSP `inlayHint` Projection

### 3.1 `GFTSPAN1` Span Table vs. `GFTDEC01` Compiler-Decision Sidecar

`GFTSPAN1` and `GFTDEC01` are strictly disjoint binary wire formats and `MUST NOT` share the same magic header:

- **`GFTSPAN1` (`Gftspan1Table` in `crates/gift-ir/src/wire.rs`)**: Pure `NodeId -> (file_id, byte_start, byte_end)` provenance table in little-endian layout:

| Offset | Size | Field | Normative Definition |
| :--- | :---: | :--- | :--- |
| `0x00` | 8 B | `magic` | ASCII `"GFTSPAN1"` (`47 46 54 53 50 41 4E 31`) |
| `0x08` | 2 B | `version` | `0x0001` |
| `0x0A` | 2 B | `flags` | Bit 0 (`0x0001`): `GFTSPAN1_FLAG_FILE_INDEX`; Bits 1..15 `MUST` be `0` |
| `0x0C` | 4 B | `span_count` | `N: u32` — number of `DebugSpan` entries |
| `0x10` | `8 * N` B | `spans` | Array of `(start: u32, end: u32)` UTF-8 byte offsets |
| `0x10 + 8 * N` | Optional | `file_table` | Present if and only if `flags & 0x0001 != 0`: `file_count: u32` followed by `file_count` entries of `(file_id: u32, uri_len: u32, uri_utf8: [u8; uri_len], node_span_end: u32)` |

- **`GFTDEC01` (Compiler Decision Sidecar)**: Dedicated little-endian stream for compiler-decision records referencing `span_id` inside `GFTSPAN1`:
  `[magic: 8B "GFTDEC01"][version: u16 = 1][flags: u16 = 0][record_count: u32]([span_id: u32][decision_kind: u8 (1..=6)][detail_len: u16][detail_utf8: [u8; detail_len]])*`.
- Backward compatibility: when `GFTSPAN1` `flags & 0x0001 == 0`, the payload is strictly `16 + 8 * N` bytes (single-file v1 format). Decoders for both `GFTSPAN1` and `GFTDEC01` `MUST` fail-closed on non-zero reserved flags, unknown `decision_kind`, truncated payloads, `start > end`, or trailing garbage bytes.

### 3.2 Optimization Pass Span Provenance Contract

Every pass in `crates/gift-ir/` `MUST` preserve `DebugSpan` provenance across transformations:
- **Already-preserving passes**: `egraph.rs`, `ipo_inliner.rs`, `sea_of_nodes_gcm.rs`.
- **Mandatory remediation passes**: `sccp_gvn_licm.rs`, `loop_opt.rs`, `alias_escape_sroa.rs`, `structurizer.rs`, and `opt.rs`. Any newly folded, rewritten, hoisted, or sunk `UpqNode` `MUST` inherit the source node's `DebugSpan`; any node merged from two origins `a` and `b` `MUST` assign `a.merge(b)`.
- **Mechanical Audit Gate**: `UpqFunctionArena::verify_span_provenance(&self) -> Result<(), SpanProvenanceError>` `MUST` assert:
  1. `self.nodes.len() == self.debug_spans.len()`;
  2. For every non-`Nop`, non-synthetic entry node `i`, `span.start <= span.end` and `span != DebugSpan::DUMMY`.

### 3.3 Backend Embedding & Runtime/Tool Decoding

`UpqModule::encode_gftspan1(&self) -> Result<Vec<u8>, WireError>` encodes the module-wide span table. Every production backend `MUST` embed or emit it:

| Backend / Target | Normative `GFTSPAN1` Embedding Location |
| :--- | :--- |
| **ELF64** (x86-64, AArch64, RISC-V64, Cranelift ELF) | Non-allocatable section `.gift_span` (`SHT_PROGBITS`, `sh_flags = 0`) |
| **Mach-O64** (AArch64/x86-64 macOS) | Section `__GIFT,__span` |
| **PE64** (Windows) | Section `.gftspan` with `IMAGE_SCN_MEM_DISCARDABLE` |
| **Wasm32 / Wasm-Det** | Wasm Custom Section named `"gift_span"` |
| **Rust-0 Ejection** | `#[doc(hidden)] pub const __GIFT_SPAN_TABLE: &[u8] = &[...];` |
| **Sidecar Output** | `giftc build --emit-spans [path]` writes `<out>.gftspan` |

**Consumer Decoding**:
- `UpqVm` (`crates/gift-runtime/`): on any runtime `Trap`, `ArithFault`, or budget exhaustion, `MUST` decode `GFTSPAN1` to symbolize the faulting `NodeId` into `file:line:col`.
- `giftc inspect --decode-spans <artifact|file.gftspan>`: dumps the full decoded `NodeId -> (file_id, byte_start..byte_end, line:col)` table.

### 3.4 LSP `textDocument/inlayHint` Real-Time Projection (6 Orthogonal `CompilerDecisionKind` Classes)

`crates/gift-lsp/src/json_rpc.rs` `MUST` advertise `inlayHintProvider: true` in `ServerCapabilities`, and `stdio_servers.rs` `MUST` dispatch `"textDocument/inlayHint"` to `ide_features::inlay_hints(index, uri, range, config)`. All hints `MUST` anchor to `GFTSPAN1`-derived UTF-16 positions, map 1-to-1 to the 6-variant `CompilerDecisionKind` enum (`#[repr(u8)]` `1..=6`), and include a structured Markdown `tooltip` plus clickable `location` when referencing another source site:

| `CompilerDecisionKind` (`u8`) | Config Key (`gift.inlayHints.*`) | Authoritative Compiler Source | Anchor Position | Label Format | Required `tooltip` Causal Details |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **1. `PerceusReuse`** | `perceus` | `gift_mem::driver::check_upq_function_mem` (`Vec<PerceusProjection>`) | End of mutating / reconstructing expr | Reuse: `reuse` (`TYPE`)<br>Fallback: `cow-fallback` | Uniqueness (`Unique`/`Shared`), object size & alignment; on `CowFallback`, exact `GFTSPAN1` location + clickable jump to the aliasing site. |
| **2. `BitWidthAndLayout`** | `bitwidth` | `gift_verify::range_cert::derive_verified_ranges` + `gift_ir::repr_synth` | End of binding or `type` decl line | Scalar: `-> u8 [0..200]`<br>Struct: `layout: 12B (-50%)` | Verified `[min, max]` interval, signedness, surface type vs. synthesized `IntRepr`, reordered field offsets, and bytes saved. |
| **3. `ColdOutlining`** | `outlining` | `gift_codegen::pgo_bolt_layout::plan_cold_outlining` + `plan_pettis_hansen_layout` | First line of cold error/`?`/`Trap` branch | `outlined -> .text.unlikely` | Block category (`ColdError`/`ColdTrap`), hot fallthrough edge count, and estimated I-Cache bytes saved. |
| **4. `DecideHole`** | `decide` | `DecideHoleRecord` + `gift_verify::decide_solver` | After `decide` expression | Unique: `=> <expr> (click to fill)`<br>Ambiguous: `? ambiguous (N witnesses)`<br>Unsat: `x unsat (MUS: K clauses)` | Expected type, active path constraint count, candidate witnesses or MARCO MUS summary, and QuickFix availability. |
| **5. `ZoneAndCalmBarrier`** | `zone` | `UpqNode::meta().zone()` + `EpochBarrier`/`ZoneBridge` | Cross-Zone call or epoch boundary | `zone-bridge` / `epoch-barrier` | Source/target Zone transition, capability gate, and CALM monotonicity status. |
| **6. `LinearLeaseConsume`** | `linear` | `gift_mem` NLL Place Trie / `BufLease` / `Secret<T>` | Final linear consumption site | `consumed (q=1)` | Linear resource kind (`BufLease`, `OneShotLease`, `Secret<T>`), consumption path coverage, and drop-point verification. |

**Noise Budget**: Trivial identity projections (e.g., `I64 -> I64` with no narrowing, non-heap scalars) `MUST` be suppressed by default. Clients `MAY` toggle all 6 classes independently via `workspace/didChangeConfiguration` keys: `gift.inlayHints.{perceus, bitwidth, outlining, decide, zone, linear}`.

## 4. First-Class `decide` Hole Protocol & MARCO MUS Solver

### 4.1 Frozen 16B `UpqNode` Representation & 10th SoA Cold Side Table

Lowering `SyntaxKind::DecideExpr` to `OpCode::Trap` is strictly forbidden. `crates/gift-ir/src/upq.rs` and `spec/machine/upq_spine_v1.json` `MUST` represent `decide` holes as first-class IR nodes without altering `size_of::<UpqNode>() == 16` (`align == 16`):

- **Opcode**: `OpCode::DecideHole = 0x65` (`UPQ_OP_MAX_VALID = 0x65`, `UPQ_OPCODE_COUNT = 102`, family `ProofCostInfoFlow`).
- **Flags**: `NodeFlags::HAS_DECIDE_HOLE = 0x4000` (Bit 14; Bit 15 `RESERVED_ZERO = 0x8000` `MUST` remain `0`).
- **NodeMeta**: `NodeMeta::pack(zone, UnwindTier::NoUnwind, MultGrade::Affine, OperandEnc::Inline3)`.
- **Inline Operands**:
  - `a: u32` = `hole_id` (index into `UpqFunctionArena::decide_holes`).
  - `b: u32` = `expected_type_id` (`TypeId` from bidirectional lowering, or `TypeId::INFER`).
  - `c: u32` = `mode_bits` (Bit 0: `strict_mode`, auto-set to `1` in `ZoneA`; Bit 1: `has_hint_str`; Bits 2..31: `0`).

**10th SoA Cold Side Table (`UpqFunctionArena::decide_holes`)**:
```rust
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DecideHoleRecord {
    pub hole_id: u32,
    pub node: NodeId,
    pub span: DebugSpan,
    pub expected_type: TypeId,
    pub strict: bool,
    pub hint: Option<String>,
    /// Active branch/contract constraints along the dominator path to this hole.
    pub path_constraints: Vec<PathConstraint>,
    /// Lexical bindings visible at the hole: (name, node_id, type_id).
    pub in_scope_bindings: Vec<(String, NodeId, TypeId)>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PathConstraint {
    pub constraint_id: u32,
    pub origin_span: DebugSpan,
    pub polarity: bool, // true = then-branch / keep / always; false = else-branch
    pub cond_node: NodeId,
    pub source_excerpt: String,
}
```

**Wall-2 TCB & Codegen Gate**: Any unresolved `OpCode::DecideHole` reaching `gift-tcb-core` or `gift-codegen` during `giftc build` or `giftc verify` `MUST` fail-closed and emit a hard error; executable code and `GFC3` certificates `MUST NOT` be produced.

### 4.2 Bidirectional Type & Path-Constraint Lowering

`FnLowerer` (`crates/gift-syntax/src/lower.rs`) `MUST` implement `lower_expr_with_expected(&mut self, node: &CstNode, expected: Option<TypeId>)` and maintain `path_stack: Vec<PathConstraint>`:
- Propagate `expected` into `DecideExpr` from `bind x: T = decide`, `fn f() -> T { decide }`, typed call arguments `foo(decide)`, and `when c { decide } else { e }`.
- Push `(cond, polarity = true)` when entering a `when` then-branch, `(cond, polarity = false)` on the `else` branch, and pop upon exit; push persistent scope constraints on `keep` and `always`.
- Upon lowering `SyntaxKind::DecideExpr`, snapshot `path_stack` and active `scopes` into `DecideHoleRecord`, emit `OpCode::DecideHole`, and return `(node_id, expected_ty)` to prevent cascading false type errors.

### 4.3 Four-State Solver & MARCO MUS / MCS Loop

`crates/gift-verify/src/decide_solver.rs` orchestrates `congruence_euf_arith` (`IdlSolver`, `EufSolver`, `NelsonOppenCombiner`), `portfolio::SolverPortfolio`, and `marco_mus::MarcoEnumerator` / `quickxplain`:

1. **Constraint Encoding**: Encode `expected_type`, `path_constraints`, `in_scope_bindings`, and enclosing postconditions into `ConstraintId`-tagged formulas `C` over unknown `?h`.
2. **Phase 1 (Existence)**:
   - If **UNSAT**: Invoke `MarcoEnumerator::new(MarcoConfig { max_mus: 3, max_mss: 64, prefer_maximal_seeds: true }).enumerate(&constraint_ids, &mut oracle, &mut budget)` to extract Minimal Unsatisfiable Subsets (`muses`) and Minimal Correction Subsets (`mcses`). Map each `ConstraintId` back to L0 source spans via `PathConstraint::origin_span` + `GFTSPAN1`, and emit `E-DECIDE-UNSAT`.
   - If **BudgetExhausted**: Emit `E-DECIDE-FUEL-EXHAUSTED`.
3. **Phase 2 (Uniqueness via Blocking Clause)**:
   - Given model `M1` synthesizing expression `e1`, assert blocking clause `?h != M1` and re-solve:
   - If **UNSAT** -> **`DecideOutcome::Unique { expr: e1, proof_steps }`**:
     - LSP emits `CodeActionKind::QUICKFIX` (`is_preferred: true`, `MachineApplicable`) replacing `decide` with `e1`.
     - `giftc fix --fill-decide` batch-fills all unique holes (subject to `SpecImmutableGuard`).
     - MCP `gift.solve_decide_hole` returns the exact `TextEdit`.
   - If **SAT** with distinct `M2 != M1` -> **`DecideOutcome::Ambiguous { witnesses: [M1, M2] }`**:
     - Emit `E-DECIDE-AMBIGUOUS` when `strict == true` (Zone A or `--strict`), else `W-DECIDE-AMBIGUOUS`, attaching both witnesses and the missing distinguishing predicate.

## 5. Salsa 2022 Sound Incremental Indexing & Diagnostic Anti-Collapse

### 5.1 Salsa 2022 Query DAG & 3-Tier `GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC` Early Cutoff

`crates/gift-lsp/src/workspace_index.rs` `MUST` implement a sound Salsa 2022 incremental query graph (backed by `salsa` under `industrial-lsp` or `gift-typeck::module_graph::IncrementalDb` in zero-wheel mode), consuming a single shared `crates/gift-ir/src/gfi2.rs` digest engine across `giftc`, `gift-typeck`, and `gift-lsp`:

1. **`#[salsa::input] SourceFile`**: `(uri, text, revision)`.
2. **`#[salsa::tracked] parse_file(file)`**: Caches `LexOutput`, `ParseOutput`, `LineIndex` (eliminating per-request `O(N)` rebuilds), and the three orthogonal 256-bit SHA-256 digests:
   - **`GFI2-GUA` (`GFI2-GUA-MOD\0`)**: Hashes ONLY exported public AST/HIR signatures (visibility, name, generic params, param names/types, return type, effect row, zone tag, public `always`/`keep`/`never` contracts, exported types/ports/units). Private items, private imports, function bodies, and trivia `MUST` be excluded.
   - **`GFI2-PRIV` (`GFI2-PRIV\0`)**: Hashes canonical trivia-stripped tokens of private items, private imports, function bodies, and function-local `check` assertions. Whitespace, comments, and byte offsets `MUST` be excluded so formatting or comment edits do not invalidate white-box tests or solver memoization.
   - **`GFI2-SRC` (`GFI2-SRC-V1\0`)**: Hashes exact raw UTF-8 source bytes; invalidates only `LineIndex`, `GFTSPAN1` byte offsets, and formatting projections.
3. **Sound Early Cutoff Law (`EdgeKind::PublicDep` vs. `EdgeKind::WhiteBox`)**:
   - Editing a comment or whitespace changes only `GFI2-SRC` (0 semantic recomputation).
   - Editing a private function body or private import changes `GFI2-PRIV` while leaving `GFI2-GUA` unchanged (`early_cutoff_hits += 1`), invalidating only the current module and its 1:1 `EdgeKind::WhiteBox` `<stem>_test.gift` sibling (zero `EdgeKind::PublicDep` downstream recomputation).
   - Editing any public parameter type, return type, effect row, public contract, or exported struct field `MUST` change `GFI2-GUA` and invalidate all transitive dependents via `RevDepCSR`.
   - All digests exposed across CLI, LSP, and MCP `MUST` be full 64-hex (256-bit) strings; 4-byte or 64-bit truncation is strictly prohibited.
4. **`#[salsa::tracked] lower_and_check_file(file)`**: Produces `Vec<RichDiagnostic>` (full `byte_span`, UTF-16 `Range`, canonical `DiagCode`, `witness`, `marco_mus`, `Vec<StructuredPatch>` tagged with `FixApplicability`) alongside all 6 `CompilerDecisionKind` projections and `decide_holes`.
5. **`#[salsa::tracked] solve_file_holes_and_vcs(file)`**: Runs on-demand under `VerifyBudget::tier1_default()` (<= 50 ms interactive budget), memoized by `(gfi2_priv_sha256, dep_gua_digests)`.

### 5.2 `legacy_crosswalk` Diagnostic Anti-Collapse & `FixApplicability` Contract

To prevent semantic distortion for AI agents and SARIF/LSP consumers, `crates/gift-ir/src/diag.rs` and `spec/machine/diagnostics_v1.json` `MUST` enforce two-tier diagnostic integrity and explicit patch safety:

1. **Tier 1 (Immediate Misrouting Remediation — 10 exact v1 targets)**:
   - `E-LEX-FORBIDDEN-AT` -> `ELexNoAt` (was `ELexBidi`)
   - `E-SYN-FORBIDDEN-SEMICOLON`, `E-SYN-NO-SEMICOLON` -> `ELexNoSemi` (was `ESynChainAssign`)
   - `E-SYN-FORBIDDEN-BLOCK-COMMENT` -> `ELexNoBlockComment` (was `ESynChainAssign`)
   - `E-SYN-FORBIDDEN-OPT-CHAIN` -> `ELexNoOptChain` (was `ESynChainAssign`)
   - `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` -> `ESynLoopCtrlOutside` (was `ESynChainAssign`)
   - `E-SYN-BIDI-TROJAN` -> `ELexBidi` (was `ESynChainAssign`)
   - `E-MEM-STACK-OVERFLOW` -> `EMemStackBound` (was `EMemAtomicZone`)
   - `E-MOD-WILDCARD-IMPORT-FORBIDDEN` -> `ESynWildcardImport` (was `EVisLeak`)
   - `E-PKG-CYCLIC-DEPENDENCY` -> `EModPkgCycle` (was `EPkgCapEscape`)
2. **Tier 2 (Lossless Subcode Preservation & `FixApplicability` Discipline)**:
   - Expose `pub fn legacy_crosswalk_detailed(raw: &str) -> Option<CrosswalkMapping>` returning `{ canonical: DiagCode, legacy_subcode: &'static str, exact: bool }`, preserving `legacySubcode` in SARIF 2.1.0 `properties` and `--llm-compact`, with zero redundant `legacy == canonical` entries.
   - Every attached fix `MUST` carry an explicit `FixApplicability` (`MachineApplicable | MaybeIncorrect | HasPlaceholders | Unspecified`). Only `MachineApplicable` patches may be auto-applied by `giftc fix` or emitted as `P|...|MachineApplicable|...` in `--llm-compact`, and every patch `MUST` pass `SpecImmutableGuard` before disk mutation.

## 6. Complete MCP 2.0 JSON-RPC Contract, LSP Boundary & CLI `--llm-compact` Protocol

### 6.1 Disjoint LSP 3.17 vs. MCP 2.0 Surface & 8-Tool Registry (`crates/gift-lsp/src/mcp_bridge.rs`)

LSP 3.17 (`giftc lsp --stdio`, `Content-Length` framing, human IDE lifecycle) and MCP 2.0 (`giftc mcp --stdio`, newline-delimited JSON-RPC 2.0, external AI agent interaction) share one Salsa 2022 `WorkspaceIndex` with zero duplicate semantic logic:

- **LSP-Exclusive Methods**: `didOpen/Change/Close`, `publishDiagnostics`, `completion` (all 58 `std.*` modules), `references`, `prepareRename`/`rename`, `codeAction` (including `Extract Function` and Zone-Aware `Auto-Import`), `formatting`, `semanticTokens/full`.
- **MCP-Exclusive Tools**: `gift.gfi2_summary`, `gift.solve_decide_hole`, `gift.export_causal_quadruple`, `gift.apply_patch_preview`.
- **Shared SSOT Projections**: `hover`, `goto_definition`, and `inlay_hints` execute identical query functions on `WorkspaceIndex`.

The MCP server `MUST` expose all **8 normative tools** in a single unified `McpTool::ALL` registry returned verbatim by `tools/list` (hiding extended tools in `tools/list` is forbidden):

| # | Tool Name | Input Parameters (JSON) | Output Payload Contract (JSON) |
| :-: | :--- | :--- | :--- |
| 1 | **`gift.check_document`** | `{ "uri": string, "text"?: string, "include_verify"?: bool }` | `{ "tool": "gift.check_document", "uri": string, "revision": u64, "gfi2_gua_sha256": "<64-hex>", "error_count": u32, "warning_count": u32, "diagnostics": [RichDiagnostic] }` where each `RichDiagnostic` contains `code`, `severity`, `range`, `byte_span: [u32, u32]`, `message`, `notes[]`, `witness?`, `marco_mus?[]`, and `machine_applicable_patches[]`. |
| 2 | **`gift.gfi2_summary`** | `{ "uri": string }` | `{ "tool": "gift.gfi2_summary", "uri": string, "revision": u64, "gfi2_gua_sha256": "<64-hex>", "gfi2_priv_sha256": "<64-hex>", "early_cutoff_hits": u64, "dependencies": [string] }` (full 64-hex digests; 4-byte truncation is forbidden). |
| 3 | **`gift.hover_symbol`** | `{ "uri": string, "position": { "line": u32, "character": u32 } }` | `{ "tool": "gift.hover_symbol", "uri": string, "symbol": string, "signature": string, "effects": [string], "zone": "ZoneA\|ZoneB\|ZoneC\|PolyZone", "span_gftspan1": Gftspan1Ref }`. |
| 4 | **`gift.goto_definition`** | `{ "uri": string, "position": { "line": u32, "character": u32 } }` | `{ "tool": "gift.goto_definition", "target_uri": string, "range": Range, "byte_span": [u32, u32], "span_id": u32 }`. |
| 5 | **`gift.solve_decide_hole`** | `{ "uri": string, "hole_id"?: u32, "position"?: Utf16Position }` | `{ "tool": "gift.solve_decide_hole", "uri": string, "hole_id": u32, "status": "Unique\|Ambiguous\|Unsat\|FuelExhausted", "unique_patch"?: Patch, "witnesses"?: [object], "marco_mus"?: [MarcoMusEntry], "mcses"?: [[u32]] }`. |
| 6 | **`gift.inlay_hints`** | `{ "uri": string, "range"?: Range, "categories"?: ["perceus"\|"bitwidth"\|"outlining"\|"decide"\|"zone"\|"linear"] }` | `{ "tool": "gift.inlay_hints", "uri": string, "hints": [{ "category": string, "position": Utf16Position, "label": string, "tooltip": string, "span_id": u32, "related_location"?: Location }] }`. |
| 7 | **`gift.export_causal_quadruple`** | `{ "uri": string, "symbol"?: string }` | `{ "tool": "gift.export_causal_quadruple", "uri": string, "schema_version": "gift.causal_quadruple.v1", "quadruples": [CausalQuadrupleV1] }`. |
| 8 | **`gift.apply_patch_preview`** | `{ "uri": string, "patches": [{ "byte_span": [u32, u32], "replacement": string }] }` | `{ "tool": "gift.apply_patch_preview", "uri": string, "before_errors": u32, "after_errors": u32, "spec_guard_blocked": bool, "remaining_diagnostics": [RichDiagnostic] }` (purely in-memory; never writes to disk). |

**Canonical JSON-RPC 2.0 `tools/call` Example (`gift.solve_decide_hole`)**:
```json
{
  "jsonrpc": "2.0",
  "id": 7,
  "method": "tools/call",
  "params": {
    "name": "gift.solve_decide_hole",
    "arguments": {
      "uri": "file:///workspace/src/ledger.gift",
      "hole_id": 0
    }
  }
}
```

### 6.2 CLI `--llm-compact` Wire Protocol (`bin/giftc/src/main.rs`)

All `giftc` diagnostic subcommands (`check`, `verify`, `lint`, `inspect`, `build`) `MUST` support `--llm-compact` and `--format <human|json|sarif|llm-compact>`:

- **Token Efficiency Target**: >= 70% token reduction compared to `miette` multi-line boxes and SARIF 2.1.0, with 100% lossless retention of diagnostic codes, all three severities (`Error`, `Warning`, `Note`), spans, witnesses, MARCO MUS/MCS, and `MachineApplicable` patches.
- **Line Grammar** (pipe-delimited `|`, escaping literal `|` as `\|` and `\n` as `\n`):
  ```text
  StatusLine  ::= "OK|" Cmd "|" Path "|fn=" U32 "|ty=" U32 "|node=" U32 "|err=0|warn=" U32
  DiagLine    ::= ("E" | "W_DIAG" | "N") "|" Path ":" L1 ":" C1 "-" L2 ":" C2 "|b" B0 ".." B1 "|" Code "|" Msg
  MarcoLine   ::= "M|mus=[" MusSpan ("," MusSpan)* "]|mcs=[" McsList "]"
  WitnessLine ::= "W|" Key "=" Val ("," Key "=" Val)*
  PatchLine   ::= "P|b" B0 ".." B1 "|" ("MachineApplicable" | "MaybeIncorrect") "|" SingleLineText
  ```
- **Stream & Exit Code Discipline**: Structured output `MUST` be written to `stdout`. Exit code `0` indicates zero errors; `1` indicates user diagnostic/verification failure; `2` indicates internal compiler or I/O failure.

## 7. Normative Conformance & Verification Gates

Implementations claiming conformance to `GIFT-AI-SPEC-04` `MUST` pass all five automated gates:

1. **Dual-Track Invariant Gate**: `giftc build` on any file containing an unresolved `decide` fails closed; `giftc inspect --export-causal-quadruple - --strict-span-audit` passes with zero `DebugSpan::DUMMY` leaks and identical SHA-256 output across repeated runs.
2. **Observability Symmetry SSOT Gate**: For any `.gift` module, all 6 `CompilerDecisionKind` projections reported by LSP `textDocument/inlayHint`, MCP `gift.inlay_hints`, and `giftc inspect --export-causal-quadruple` `MUST` be 100% identical, and `GFTSPAN1` vs. `GFTDEC01` wire records `MUST` decode without magic collision.
3. **Salsa 2022 Soundness Red-Team Gate**: Mutating any public parameter type, return type, effect row, contract, or struct field `MUST` flip `gfi2_gua_sha256` and recompute dependents; mutating only a private function body or private import `MUST` increment `early_cutoff_hits` with zero `EdgeKind::PublicDep` downstream recomputation; mutating only comments/whitespace `MUST` leave both `gfi2_gua_sha256` and `gfi2_priv_sha256` unchanged.
4. **Diagnostic Anti-Collapse & MCP Completeness Gate**: Unit tests over all legacy diagnostic mappings `MUST` verify zero cross-subsystem misrouting, explicit `FixApplicability`, and valid SARIF 2.1.0 + `--llm-compact` serialization; MCP `tools/list` `MUST` advertise all 8 tools in `McpTool::ALL`.
5. **JSON Schema Draft 2020-12 Gate**: Every emitted `gift.causal_quadruple.v1` JSONL line `MUST` validate against `spec/causal_quadruple.schema.json` with zero schema errors.
