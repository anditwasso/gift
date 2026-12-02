> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/spec/README.md)

# Gift Core v1.0 — Normative Specification Navigator

This directory is the single authoritative home for the **Gift Core v1.0** normative language, semantics, IR, verification, wire-protocol, and toolchain specifications. Every document below occupies a mutually exclusive, collectively exhaustive (MECE) ownership boundary.

For live implementation status and active engineering gaps, see [Project Status](../PROJECT_STATUS.md) and [Open Gaps](../OPEN_GAPS.md). For practical guides and conceptual explanations, see the [Documentation Portal (Diátaxis)](../docs/README.md). For zero-keyword industrial domain architectures (`D01`–`D10`), see [10 World Industry Domains](../docs/domains/README.md). For mechanized Lean 4 abstract models and axiom audits, see [Lean 4 Proof Suite](../proofs/lean4/README.md). For the compact single-file AI authoring contract, see [`llms-spec.txt`](../llms-spec.txt).

## 1. Core Language and Architecture Specifications (`00`–`09`)

These ten specifications define the normative engineering contract for Gift's surface language, static analysis, compiler IR, backends, independent Wall 2 verifier, binary wire formats, toolchain, and dual-wall workspace topology.

| Chapter | Specification | Authoritative Scope & Non-Overlapping Responsibility |
| :---: | :--- | :--- |
| **00** | [Constitution and Boundaries](00_CONSTITUTION_AND_BOUNDARIES.md) | Selective Control philosophy, 4+1 $\lambda_{\text{GUA}}$ basis, Tier 0/1/2 governance, 4-element `ZoneTag` lattice (`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI`/`PolyZone`), disjoint `ABI-S1`–`ABI-S4` vs. `GATE-Z1`–`GATE-Z5` seams, license whitelist, proof-tier honesty (`L1`/`L2`/`L3`), observability symmetry, 8 hard walls, 8 Pareto trade-offs, and 10-domain zero-keyword coverage constitution. |
| **01** | [Lexer, 21-Word Grammar, and Formatter](01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | UTF-8 lexical rules, Bidi rejection, frozen 21-word strict LL(1) grammar (`17 + 2 + 2`), 18-level Pratt operator precedence, newline ASI Mealy machine, and lossless canonical formatting (`gift fmt`). |
| **02** | [Type System, Effects, and Semantics](02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | $\mathbf{JPI}_5$ five-dimensional principal inference, variance rules, trait-free coherence without user specialization, first-order `port` effect rows, 5-axis negative capability lattice, and module/package visibility. |
| **03** | [Memory, MVS-2A, Linearity, and Concurrency](03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | MVS-2A value semantics, tri-state Perceus `rc_word`, non-escaping `FrozenView<T>`, `never: CowClone`, 3-tier linear unwinding (`L-Strict`/`L-Iso`/`L-Adj`), Place Trie + Brandner 64-loan NLL, zero-`Pin` `BufLease<S, N>`, `Disjoint Fork-Join`, `CausalFrame`, and `PCT-d` deterministic scheduling. |
| **04** | [GPQ-SSA IR and Core Algorithms](04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | 128-bit `UpqNode` SSA IR (101 opcodes, 16 flag bits), Fuel-Bounded E-Graph, SCCP/GVN/LICM, global code motion, liveness and 64B cache-line layout, IPO inlining, CFG structurization, and automatic bitwidth/wire-tag synthesis. |
| **05** | [Direct-IR Backends and ABI](05_DIRECT_IR_BACKENDS_AND_ABI.md) | Direct zero-`rustc` emission for x86-64 (ELF64/PE32+), AArch64 (ELF64/Mach-O64), RISC-V 64 (ELF64), Wasm-Det, and SPIR-V 1.6, optional 3-zone Rust-0 ejection, polyglot bindings (`rust`, `ts`, `py`, `wit`), and `GFABI1` calling conventions. |
| **06** | [Verification Engine and Wall 2 TCB](06_VERIFICATION_AND_WALL2_TCB.md) | Deterministic Wall 1 solver tiers (in-process Octagon/`QF_IDL`, Z3/cvc5 + `carcara`, Spacer CHC, QuickXplain/MARCO MUS) and isolated 4-tier Wall 2 microkernel TCB (`gift-tcb-core`, 12 zero-dependency domain microkernels, `gift-verdict-mux`, and `Wall 2C v2` constant-time gates). |
| **07** | [Wire Protocols and ABI Seams](07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | Byte-exact layouts, domain-separated digests, and invariants for `GFC3-v1 Raw`, `GFCBOR1`, `GFABI1`, `GFI2-GUA`, `GSP2`, `GFTREC01`, `GFTSPAN1`, `GFCAS2`, and the four frozen binary core-extension seams (`ABI-S1`–`ABI-S4`). |
| **08** | [Toolchain, Testing, LSP, and Package Security](08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | CLI, LSP 3.17, and MCP 2.0 contracts, zero-`@` test/DST/fuzz/bench discovery, Salsa 2022 incremental compilation, `GFCAS2-Pkg` zero-RCE supply-chain security, and tiered Zone C FFI isolation. |
| **09** | [Workspace Topology and Execution Plan](09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | Acyclic dual-wall workspace crate topology, strict Wall 1 / Wall 2 dependency isolation, 3-binary packaging split, 6-way cross-architecture Diverse Double-Compiling (DDC), and release acceptance gates. |

## 2. Formal Semantics and AI Observability Specifications (`01`–`04`)

These four formal specifications provide mechanized-proof-ready mathematical definitions (typing judgments, operational/cost rules, memory/ABI state transitions, and causal observability protocols) aligned directly with `proofs/lean4/`.

| ID | Specification | Authoritative Mathematical & Protocol Scope |
| :---: | :--- | :--- |
| **F-01** | [Formal Type and Effect System ($\lambda_{\text{GUA}}$)](01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) | Graded dependent Call-by-Push-Value (CBPV) static semantics over the 4+1 irreducible basis ($\mathcal{Q}_{\text{comonad}} \perp \mathcal{I}_{\text{Oct}} \perp \mathcal{E}_{(\le_k, \le_t)} \perp \mathcal{T}_{\text{epoch}} \oplus \mathbf{Ref}_{\mathcal{K}, \pi}$), typing/subtyping/effect judgments, and progress/preservation foundations. |
| **F-02** | [Operational and Cost Semantics](02_OPERATIONAL_AND_COST_SEMANTICS.md) | Small-step and big-step CBPV operational semantics, Calf/AARA 5-dimensional cost monoid, Perceus FBIP reuse cost-bisimulation separating observational equivalence from cost equivalence, and recovery/nursery/CPS dynamic execution rules. |
| **F-03** | [Memory, Concurrency, and ABI Model](03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md) | Four-axis memory orthogonality law (value presence, data cardinality, resource multiplicity, physical aliasing), five-state Perceus runtime LTS, weak-memory concurrency rules, zone isolation invariants, and frozen ABI formalization. |
| **F-04** | [Dual-Track Regulator and Causal Quadruple Spec](04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) | Production Hard Hiding vs. Full X-Ray Observability Symmetry, `gift.causal_quadruple.v1` four-layer offline training/audit protocol, `--llm-compact` diagnostic wire format, and MCP 2.0 tool contract. |

## 3. Normative Appendices (`spec/appendices/`)

| Appendix | Document | Authoritative Scope |
| :---: | :--- | :--- |
| **A** | [Red-Team 64 Vectors and Benchmarks](appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) | 64 adversarial security, memory, type, and certificate-forgery test vectors paired with reproducible benchmark methodology. |
| **B** | [Extension 24 Algorithms and `decide`](appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | Reference specifications for 24 compiler, solver, and numeric algorithms plus the four-state first-class `decide` typed-hole solver lifecycle. |
| **C** | [Repository Reality Delta (Prior Baseline)](appendices/C_REPO_REALITY_DELTA_94D27B90.md) | Historical baseline delta recorded at specification import comparing normative targets against initial repository implementation state. |

## 4. Machine-Readable Contracts, Schemas, and Verifiers

Machine-readable contracts outrank prose summaries. Run `python -B spec/machine/check_clean_spec.py` to mechanically verify LL(1) grammar freedom from conflicts, exact `UpqNode` and wire-struct byte layouts, diagnostic code registration, Lean 4 theorem/axiom hygiene, and zero cross-file drift.

| Artifact | Path | Contract Role |
| :--- | :--- | :--- |
| **Rust 2024 Zone Matrix** | [`rust2024_zone_abc_matrix.json`](rust2024_zone_abc_matrix.json) | Permissibility, lint profiles, and Wall 2 audit mapping across `ZoneA`, `ZoneB`, `ZoneC-Safe`, and `ZoneC-UnsafeFFI`. |
| **Causal Quadruple Schema** | [`causal_quadruple.schema.json`](causal_quadruple.schema.json) | JSON Schema Draft 2020-12 contract for `gift.causal_quadruple.v1` JSONL records. |
| **Specification Provenance Lock** | [`SSOT_LOCK.json`](SSOT_LOCK.json) | Content hashes and import provenance for the normative specification bundle. |
| **21-Word LL(1) EBNF Grammar** | [`machine/grammar_21word.ebnf`](machine/grammar_21word.ebnf) | Authoritative LL(1) grammar checked for 0 FIRST/FOLLOW conflicts and zero legacy tokens. |
| **Diagnostic Registry** | [`machine/diagnostics_v1.json`](machine/diagnostics_v1.json) | Exhaustive registry of all normative error and warning diagnostic codes, severities, and owning subsystems. |
| **UPQ Spine Contract** | [`machine/upq_spine_v1.json`](machine/upq_spine_v1.json) | Contiguous 128-bit `UpqNode` bit offsets, 101 opcode families, 16 flag bits, 21 keywords, and Wall 2 microkernel bitmasks. |
| **Wire Protocols Contract** | [`machine/wire_protocols_v1.json`](machine/wire_protocols_v1.json) | Byte-exact field offsets and struct sizes for all frozen binary headers and ABI envelopes. |
| **Proof Registry** | [`machine/proof_registry_v1.json`](machine/proof_registry_v1.json) | Indexed Lean 4.36.0 modules, theorem totals, build status, and `axiom-check` audit metadata. |
| **Red-Team Manifest** | [`machine/redteam_64_manifest.json`](machine/redteam_64_manifest.json) | Machine-readable catalog of the 64 adversarial verification vectors. |
| **Zero-Drift Checker** | [`machine/check_clean_spec.py`](machine/check_clean_spec.py) | Automated static verifier enforcing cross-spec, EBNF, wire-layout, diagnostic, and Lean registry consistency. |
| **Preserved Import Snapshots** | [`machine/repo_fused/`](machine/repo_fused/) | Read-only baseline manifests (`stdlib_58_manifest.json`, `contracts_index.json`, `repo_diagnostics_crosswalk.json`, `repo_governance_fusion.json`, `repo_extra_anchors.json`). |
