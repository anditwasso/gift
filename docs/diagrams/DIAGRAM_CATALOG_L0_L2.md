> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/diagrams/DIAGRAM_CATALOG_L0_L2.md)

# Gift Open-Source Visual Architecture Catalog (L0–L2: G01–G14, G29–G30)

> **Scope**: Complete L0 (First-Impression Mental Model & Global Domain Closure), L1 (Language & Algebra), and L2 (Compiler, TCB & MECE Constitution) Mermaid diagram catalog (`G01`–`G14`, `G29`–`G30`).
> **Compatibility**: Mermaid v10/v11 native syntax; zero syntax errors; pure English labels; unified WCAG AA (`>= 4.5:1`) high-contrast palette compatible with both Light and Dark GitHub/docs themes.
> **Source Directory**: `docs/diagrams/mmd/G01_hero_architecture.mmd` through `docs/diagrams/mmd/G14_ir_gftspan1_traceability.mmd`, plus flagship L0/L2 diagrams `mmd/G29_world_ten_industry_domains.mmd` and `mmd/G30_mece_boundary_constitution.mmd`.

## Unified Academic Color Tokens (Light / Dark Dual-Compatible)

| Semantic Role | Class Token | Fill | Stroke | Text | Contrast Ratio | Usage |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| **Zone A / Pure Kernel / Wall 2 TCB** | `zoneA` | `#E8F5E9` | `#2E7D32` | `#1B5E20` | 7.4:1 | `core_domain`, `gift-tcb-core`, 12 microkernels, Lean 4 kernel, proven bounds |
| **Zone B / Managed Orchestration / IR** | `zoneB` | `#E3F2FD` | `#1565C0` | `#0D47A1` | 8.1:1 | `UpqModule`, `gift-ir`, `app_workflow`, frontend/analysis spine |
| **Zone C / Untrusted Boundary / Host** | `zoneC` | `#FFF3E0` | `#E65100` | `#BF360C` | 6.2:1 | `host_runtime`, Wall 1 solvers/backends, FFI ports, escaped atomic RC |
| **Security Redline / Air-Gap / Halt** | `redline` | `#FFEBEE` | `#C62828` | `#B71C1C` | 6.9:1 | `GFC3-v1` air-gap, raw disk re-hash, `Outcome4::Halt`, forbidden edges |
| **ABI Seams / Provenance / Frozen** | `seam` | `#F3E5F5` | `#6A1B9A` | `#4A148C` | 10.1:1 | Frozen seams S1–S5, `GFTSPAN1` reverse channel, `PureFrozen` state |
| **Neutral / Pipeline / Entrypoint** | `neutral` | `#ECEFF1` | `#455A64` | `#263238` | 11.4:1 | Source inputs, standard toolchain steps, subsumed pass groups |

## Master Index (L0–L2)

| ID | Layer | File | Diagram Type | Target Documents |
| :---: | :---: | :--- | :--- | :--- |
| **G01** | L0 | `mmd/G01_hero_architecture.mmd` | `flowchart TB` | `README.md (Top Hero Section)` |
| **G02** | L0 | `mmd/G02_selective_control_tripartition.mmd` | `flowchart LR` | `README.md`, `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md` |
| **G03** | L0 | `mmd/G03_cognitive_tax_quadrant.mmd` | `quadrantChart` | `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`, `docs/guides/POLYGLOT_MIGRATION.md` |
| **G04** | L0 | `mmd/G04_quickstart_workflow.mmd` | `flowchart LR` | `docs/tutorials/QUICKSTART.md`, `docs/reference/CLI_REFERENCE.md` |
| **G05** | L1 | `mmd/G05_lambda_gua_algebra.mmd` | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md` |
| **G06** | L1 | `mmd/G06_three_zone_antichain_seams.mmd` | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`, `docs/adr/ADR-075` |
| **G07** | L1 | `mmd/G07_rust2024_ejectable_workspace.mmd` | `flowchart TB` | `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`, `docs/adr/ADR-075` |
| **G08** | L1 | `mmd/G08_frozen_21word_lexer_cst.mmd` | `flowchart LR` | `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`, `docs/guides/AUTHORING_IDIOMATIC_GIFT.md` |
| **G09** | L1 | `mmd/G09_cap_lattice_outcome4.mmd` | `flowchart LR` | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`, `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |
| **G10** | L2 | `mmd/G10_single_spine_pipeline.mmd` | `flowchart TB` | `ARCHITECTURE.md`, `docs/architecture/README.md`, `docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md` |
| **G11** | L2 | `mmd/G11_wall1_wall2_gfc3_dataflow.mmd` | `flowchart LR` | `TRUST_BOUNDARY.md`, `spec/06_VERIFICATION_AND_WALL2_TCB.md` |
| **G12** | L2 | `mmd/G12_mvs2a_perceus_state_machine.mmd` | `stateDiagram-v2` | `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |
| **G13** | L2 | `mmd/G13_five_kernel_algebra_map.mmd` | `flowchart LR` | `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`, `docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md` |
| **G14** | L2 | `mmd/G14_ir_gftspan1_traceability.mmd` | `flowchart TB` | `spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`, `docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` |
| **G29** | L0 | `mmd/G29_world_ten_industry_domains.mmd` | `flowchart TB` | `docs/domains/README.md`, `docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`, `docs/architecture/README.md` |
| **G30** | L2 | `mmd/G30_mece_boundary_constitution.mmd` | `flowchart TB` | `docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`, `ARCHITECTURE.md`, `GOVERNANCE.md` |

## Layer L0 — First-Impression Mental Model (G01–G04)

### G01: Gift Hero Architecture Overview (Single-Spine Compiler, Dual-Wall TCB, and 96-Module Lean 4 Kernel)

- **Source File**: `mmd/G01_hero_architecture.mmd`
- **Target Documents**: `README.md (Top Hero Section)`
- **SSOT Anchor**: `Cargo.toml + BOUNDARY_MANIFEST.json + proofs/lean4`
- **Caption**: End-to-end Gift architecture: a 21-word LL(1) surface lowers through a 12-crate untrusted compiler and runtime (Wall 1), crosses a pure byte-stream GFC3-v1 air-gap into a 15-crate zero-dependency verifier island (Wall 2), and is cross-checked by a 96-module Lean 4.36.0 formal kernel.
- **Design Semantics**: Establishes the primary 10-second mental model for open-source visitors. Blue nodes denote the untrusted Wall 1 compiler/IR/runtime plane; crimson denotes the pure byte-stream GFC3-v1 air-gap with zero shared crates; green denotes the air-gapped Wall 2 TCB (<=2,000 SLOC core + 12 peer-isolated microkernels + <=220 SLOC verdict mux) and the Lean 4 formal proof kernel.

```mermaid
flowchart TB
    SRC["21-Word LL(1) .gift Source<br/>Zero @ / ; / Macros · Pure Domain Intent"]

    subgraph W1["Wall 1: Untrusted Compiler, Runtime & Tooling (12 Crates · Industrial Wheels)"]
        direction LR
        FE["gift-syntax<br/>SWAR Lexer · ASI · CST"]
        IR["gift-ir<br/>16B UpqNode SSA Spine<br/>101 Opcodes · K1-K5 12-Pass"]
        CHK["Static Analysis<br/>gift-typeck · gift-mem · gift-effect"]
        VER["gift-verify<br/>i128 Range · CEGAR Octagon<br/>AARA LP · GFC3 Emitter"]
        CG["gift-codegen<br/>Direct 7 Targets · Cranelift AOT<br/>Wasm32 · Rust-0 3-Zone Eject"]
        RT["gift-runtime & Tooling<br/>UpqVm · StdHostBridge<br/>gift-lsp (LSP/MCP) · gift-ops"]

        FE --> IR
        IR --> CHK --> IR
        IR --> VER
        IR --> CG
        IR --> RT
    end

    WIRE["GFC3-v1 Raw Certificate + Artifact SHA-256<br/>Zero Shared Crates · Pure Byte-Stream Air-Gap"]

    subgraph W2["Wall 2: Air-Gapped TCB Island (15 Crates · 0 External Deps · forbid(unsafe_code))"]
        direction LR
        T0["Tier 0: gift-tcb-core<br/>no_std · <= 2,000 SLOC<br/>LRAT · EqChain · I256 Farkas"]
        T1["Tier 1: 12 Domain Microkernels<br/>tcb/gift-mk-* · no_std<br/><= 450 SLOC each · Zero Peer Deps"]
        T2["Tier 2: gift-verdict-mux<br/>no_std · <= 220 SLOC<br/>Fail-Closed ProfileVerdict"]

        T1 --> T0
        T0 --> T2
        T1 --> T2
    end

    LEAN["Lean 4.36.0 Formal Kernel (proofs/lean4)<br/>96 Modules · 0 sorry · 0 Custom Axioms<br/>L1 Abstract + L2 Wire/IR + L2.5 Rust-TCB 28/28"]

    SRC --> FE
    VER -. "Untrusted Proof Bytes" .-> WIRE
    CG -. "Emitted Binary / Artifact" .-> WIRE
    WIRE --> T0
    WIRE --> T1
    LEAN -. "L2.5 Mechanical Cross-Check" .-> T0

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef redline fill:#FFEBEE,stroke:#C62828,color:#B71C1C,stroke-width:2px

    class SRC,FE,IR,CHK,VER,CG,RT zoneB
    class WIRE redline
    class T0,T1,T2,LEAN zoneA
```

### G02: 30-Second Mental Model and Selective Control Tripartition

- **Source File**: `mmd/G02_selective_control_tripartition.mmd`
- **Target Documents**: `README.md`, `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`
- **SSOT Anchor**: `spec/00_CONSTITUTION_AND_BOUNDARIES.md + proofs/lean4`
- **Caption**: Selective Control separates irreducible human domain intent (Partition A) from zero-entropy compiler-derived machine representations (Partition B) and explicit, fail-closed open-world boundaries (Partition C).
- **Design Semantics**: Visualizes Gift's core philosophy without wall-of-text tables. Green encodes Partition A (human intent); blue encodes Partition B1-B3 (deterministic machine derivation with H(repr|AST)=0); amber encodes Partition C (undecidable math, host OS/FFI, and distributed failure) feeding a monotonic evidence meet.

```mermaid
flowchart LR
    DEV["Human / AI Author<br/>Writes Minimal Domain Model"]

    subgraph PA["Partition A: Human Domain Intent (Irreducible · 21 Frozen Keywords)"]
        A1["Value & Conservation<br/>type · always · keep · never"]
        A2["Spacetime & Units<br/>Decimal&lt;S&gt; · SI unit · within"]
        A3["Capabilities & Failure<br/>port · Zone A/B/C · Outcome4"]
    end

    subgraph PB["Partition B: Zero-Entropy Machine Representation (Compiler-Derived)"]
        B1["B1 Syntax & Inference<br/>JPI5 Local Inference · Newline ASI<br/>GFI2-GUA Interface Hash"]
        B2["B2 Width & Layout<br/>i128/Octagon VerifiedRange<br/>Zero-Pad Structs · Trap Erasure"]
        B3["B3 Memory & Concurrency<br/>Lifetime-Free MVS-2A · Perceus Reuse<br/>Zero-Pin BufLease · PersistedCps"]
    end

    subgraph PC["Partition C: Undecidable & Open-World Boundary (Explicit, Fail-Closed)"]
        C1["Undecidable Math (QF_NIA)<br/>Explicit decide(&quot;reason&quot;) -&gt; Trust"]
        C2["Host OS / FFI / Network<br/>Explicit port + Untrusted&lt;T&gt; Taint"]
        C3["CAP / Partial Failure<br/>Outcome4: Ok | Fail | Cancel | Halt"]
    end

    OUT["Verified Artifact<br/>Native / Wasm32 / Rust-0 + GFC3"]

    DEV --> PA
    PA -->|"H(repr | AST) = 0"| PB
    PA -->|"Math / OS / CAP Limits"| PC
    PB --> OUT
    PC -->|"Monotonic Meet (No Laundering)"| OUT

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class DEV,OUT neutral
    class A1,A2,A3 zoneA
    class B1,B2,B3 zoneB
    class C1,C2,C3 zoneC
```

### G03: Selective Control vs. Legacy Languages Cognitive Tax Quadrant

- **Source File**: `mmd/G03_cognitive_tax_quadrant.mmd`
- **Target Documents**: `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`, `docs/guides/POLYGLOT_MIGRATION.md`
- **SSOT Anchor**: `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md + spec/00`
- **Caption**: Qualitative positioning of Gift against mainstream systems, application, and proof languages across manual representation/memory tax (X-axis) and static/formal verification depth (Y-axis).
- **Design Semantics**: Uses Mermaid's native quadrantChart with high-contrast academic palette tokens to highlight why Gift targets the top-left Pareto frontier (minimal manual representation tax paired with deep static and certificate-backed guarantees).

```mermaid
%%{init: {'theme': 'base', 'themeVariables': {'quadrant1Fill': '#E3F2FD', 'quadrant2Fill': '#E8F5E9', 'quadrant3Fill': '#ECEFF1', 'quadrant4Fill': '#FFF3E0', 'quadrant1TextFill': '#0D47A1', 'quadrant2TextFill': '#1B5E20', 'quadrant3TextFill': '#263238', 'quadrant4TextFill': '#BF360C', 'quadrantPointFill': '#1565C0', 'quadrantPointTextFill': '#111827', 'quadrantTitleFill': '#1F2937', 'quadrantXAxisTextFill': '#1F2937', 'quadrantYAxisTextFill': '#1F2937'}}}%%
quadrantChart
    title Cognitive Tax vs. Static & Formal Verification Depth
    x-axis "Low Manual Representation Tax" --> "High Manual Representation Tax"
    y-axis "Runtime / Informal Checks" --> "Deep Static & Formal Guarantees"
    quadrant-1 "High Assurance, High Tax"
    quadrant-2 "Pareto Frontier (Selective Control)"
    quadrant-3 "Low Tax, Runtime Checks"
    quadrant-4 "Manual Control, Unsafe Defaults"
    "Gift (Selective Control)": [0.18, 0.88]
    "Lean 4 / Coq": [0.78, 0.95]
    "Rust": [0.72, 0.68]
    "Zig": [0.75, 0.34]
    "C / C++": [0.89, 0.20]
    "Go": [0.28, 0.36]
    "Python": [0.14, 0.16]
```

### G04: 5-Minute Quickstart Developer Workflow

- **Source File**: `mmd/G04_quickstart_workflow.mmd`
- **Target Documents**: `docs/tutorials/QUICKSTART.md`, `docs/reference/CLI_REFERENCE.md`
- **SSOT Anchor**: `crates/giftc + crates/gift-verifier + examples/v1_showcase (7 Showcases)`
- **Caption**: End-to-end 5-minute developer workflow connecting the six core giftc actions (check, run, inspect, build, verify, eject) with the independent Wall 2 gift-verifier binary and all 7 showcase entrypoints.
- **Design Semantics**: Guides new adopters through a concrete command sequence from source entry to verified native binaries or ejected Rust 2024 workspaces. Blue denotes Wall 1 CLI stages; green denotes independent Wall 2 verification; amber denotes deployment/ejection outputs.

```mermaid
flowchart LR
    EX["7 Showcase Entrypoints<br/>examples/v1_showcase/01..07<br/>Single-File · Multi-File · Full-Stack"]

    subgraph CLI["giftc Single-Binary Developer Loop (Wall 1)"]
        direction LR
        S1["1. giftc check<br/>LL(1) · JPI5 · MVS-2A · Effects"]
        S2["2. giftc run<br/>UpqVm + StdHostBridge<br/>Fast Dev Execution"]
        S3["3. giftc inspect<br/>VerifiedRange · ReprSynth<br/>Perceus Reuse · CALM RTT"]
        S4["4. giftc build<br/>--target cranelift-exe | wasm32<br/>Emits Artifact + GFC3-v1"]

        S1 --> S2 --> S3 --> S4
    end

    S5["5. gift-verifier verify<br/>Independent Wall 2 Binary<br/>Air-Gapped GFC3 Check -> Verdict"]
    S6["6. giftc eject --rust2024<br/>Standalone 3-Zone Workspace<br/>Zero Gift Compiler Lock-In"]

    EX --> S1
    S4 -->|"Binary + .gfc3"| S5
    S4 -. "Optional Rust-0 Exit" .-> S6

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class EX neutral
    class S1,S2,S3,S4 zoneB
    class S5 zoneA
    class S6 zoneC
```

## Layer L1 — Language, Algebra & Isolation Boundaries (G05–G09)

### G05: 4+1 Orthogonal Mother Algebra (lambda_GUA) and Three Canonical Bridge Laws

- **Source File**: `mmd/G05_lambda_gua_algebra.mmd`
- **Target Documents**: `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`
- **SSOT Anchor**: `spec/00_CONSTITUTION_AND_BOUNDARIES.md + proofs/lean4/Gift/V1`
- **Caption**: Commutative structure of Gift's 4+1 orthogonal mother algebra: four computational dimensions (Q_comonad, I_Oct, E_(<=k,<=t), T_epoch) coupled by three canonical bridge laws (Phi, lambda_{q,e}, V_t) and projected through the meta-level proof/observability boundary Ref_(K,pi).
- **Design Semantics**: Translates the formal LaTeX specification into an immediately readable commutative architecture diagram. Blue represents the four orthogonal computational algebras; green represents the meta-level certificate projection and Wall 2 linear verifier.

```mermaid
flowchart TB
    SURF["21-Word LL(1) Surface Grammar"]

    subgraph CORE["lambda_GUA: Four Orthogonal Computational Dimensions"]
        Q["Q_comonad (Contravariant)<br/>Multiplicity {0, 1, omega}<br/>MVS-2A Ownership · Perceus Reuse"]
        I["I_Oct (Covariant)<br/>Numeric & Index Constraints<br/>Intervals -> Packed Octagons -> Polyhedra"]
        E["E_(<=k, <=t) (Covariant)<br/>Effect & Recovery Bilattice<br/>Effect Rows · Outcome4 · Timed MPST"]
        T["T_epoch (Fibration)<br/>Zero-Downtime Evolution<br/>Axiom A2 Schema / Typestate / CPS Lens"]

        I -->|"Bridge 1: Phi : I -> Q<br/>AARA Binomial LP Potential"| Q
        Q <-->|"Bridge 2: lambda_{q,e}<br/>Modal Resource-Effect Distrib."| E
        E -->|"Bridge 3: V_t<br/>Monotonic Epoch Ratchet"| T
        I -. "Bounded Fuel / Stack" .-> E
    end

    subgraph META["+1 Meta-Level World Boundary Algebra"]
        REF["Ref_(K, pi)<br/>GFC3-v1 Proof Certificates<br/>GFTSPAN1 Observability & Projection"]
    end

    WALL2["Wall 2 Linear Verifier<br/>gift-tcb-core + 12 Microkernels"]

    SURF -->|"Deterministic Desugar"| CORE
    Q --> REF
    I --> REF
    E --> REF
    T --> REF
    REF -->|"Sound Projection (Zero TCB Leak)"| WALL2

    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class SURF neutral
    class Q,I,E,T zoneB
    class REF,WALL2 zoneA
```

### G06: Three-Zone Antichain Lattice (Z_A <: Z_B <: Z_C) and Frozen ABI Seams S1-S5

- **Source File**: `mmd/G06_three_zone_antichain_seams.mmd`
- **Target Documents**: `spec/00_CONSTITUTION_AND_BOUNDARIES.md`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`, `docs/adr/ADR-075`
- **SSOT Anchor**: `spec/00 + spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md + ADR-075`
- **Caption**: Physical anti-slippage topology enforcing strictly downward dependencies (Zone C -> Zone B -> Zone A), redlined forbidden reverse imports, and the five frozen ABI seams (S1 GFPORT1 through S5 GFABI1/Host Bridge).
- **Design Semantics**: Color-codes the three security/purity zones (green Zone A, blue Zone B, amber Zone C) alongside purple frozen ABI seams. Dashed cross-terminated edges explicitly denote compile-time and CI-enforced dependency prohibitions.

```mermaid
flowchart TB
    subgraph ZC["Zone C (Z_C): External Host & FFI Boundary (host_runtime / app_host)"]
        ZC_BODY["OS I/O · Network · Wall Clock · FFI<br/>Effect-Pruned External Crates · Panic Firewall<br/>Untrusted&lt;T&gt; Ingress · CapabilityGate (--allow-*)"]
    end

    subgraph ZB["Zone B (Z_B): Managed Effectful Workflows (app_workflow / dist_m2)"]
        ZB_BODY["Port Traits · Explicit Effect Rows (by Eff)<br/>Outcome4 Recovery · PersistedCps (GSP2) · CALM Tiers<br/>Perceus Managed Heap · Bounded Collections"]
    end

    subgraph ZA["Zone A (Z_A): Pure Deterministic Kernel (core_domain / core_m0)"]
        ZA_BODY["#![no_std] · Zero External Deps · Zero Heap Alloc<br/>Zero CowClone · No Ambient Clock / PtrInt / TestOnly<br/>Total Terminating Logic + Conservation Contracts"]
    end

    subgraph SEAMS["Frozen Core-Extension & Host ABI Seams (S1-S5)"]
        direction LR
        S1["S1: GFPORT1 (96B)<br/>align=8 · GFCBOR1 + Outcome4"]
        S2["S2: BudgetEntryV1 (24B)<br/>8 Resource Kinds · Monotonic"]
        S3["S3: GFC3 EXT_CALL (0b110)<br/>Read-Only Slice · Fail-Closed"]
        S4["S4: UpqViewV1 (208B)<br/>Zero-Copy 10-Section SoA"]
        S5["S5: GFABI1 & Host Bridge<br/>StdHostBridge / NativeHostAbi<br/>CausalFrame-M64 Boundary"]
    end

    ZC_BODY -->|"ALLOWED: Dependency & Capability Injection"| ZB_BODY
    ZB_BODY -->|"ALLOWED: Pure Kernel Call"| ZA_BODY
    ZC_BODY -->|"ALLOWED: Direct Pure Kernel Call"| ZA_BODY

    ZA_BODY -.-x|"FORBIDDEN: Z_A MUST NOT depend on Z_B/Z_C"| ZB_BODY
    ZB_BODY -.-x|"FORBIDDEN: Z_B MUST NOT import concrete Z_C adapters"| ZC_BODY

    ZC_BODY <-->|"Cross-Boundary Contract"| SEAMS
    ZB_BODY <-->|"Port & Budget Enforcement"| SEAMS

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:1.5px

    class ZA_BODY zoneA
    class ZB_BODY zoneB
    class ZC_BODY zoneC
    class S1,S2,S3,S4,S5 seam
```

### G07: Ejectable Rust 2024 Three-Zone Workspace Isolation

- **Source File**: `mmd/G07_rust2024_ejectable_workspace.mmd`
- **Target Documents**: `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`, `docs/adr/ADR-075`
- **SSOT Anchor**: `crates/gift-codegen/src/rust_backend.rs + ADR-075`
- **Caption**: Stage 6A 9-pass Rust-0 emission spine producing a standalone, 100% #![forbid(unsafe_code)] Rust 2024 workspace with strict three-zone crate boundaries (core_domain <- app_workflow <- host_runtime) and zero Gift compiler dependencies.
- **Design Semantics**: Replaces linear text lists with a spatial firewall view showing both the 9-pass optimization/audit pipeline (including the R01-R16 10,000 bps gate) and the ejected Cargo workspace compiled by standard rustc.

```mermaid
flowchart TB
    UPQ["Verified UpqModule + i128 VerifiedRange + Layout Plan"]

    subgraph PIPE["Stage 6A Single Emission Spine (9-Pass Rust-0 Codegen)"]
        P1["Pass 1-3: Borrow Elision · Range Arith · Iterator Fusion"]
        P2["Pass 4-6: #[repr(u8)] Niche · Zero-Pad Struct · Gated const fn"]
        P3["Pass 7-8: no_std Errors · R01-R16 Audit (10,000 bps Gate)"]
        P4["Pass 9: Deterministic 3-Zone Workspace Emission"]
        P1 --> P2 --> P3 --> P4
    end

    subgraph WS["Ejected Rust 2024 Workspace (100% #![forbid(unsafe_code)] · Zero Gift Deps)"]
        direction TB
        HR["Zone C: host_runtime (Single Composition Root)<br/>Effect-Pruned crates.io Wheels (default-features = false)<br/>Prod OS Adapters | Dst Seeded Sim Adapters"]
        AW["Zone B: app_workflow<br/>Port Traits + Workflow State Machines<br/>Depends ONLY on core_domain"]
        CD["Zone A: core_domain<br/>#![no_std] · 0 External Cargo Deps<br/>Domain Types + Pure Logic + Checked/Proven Arith"]

        HR --> AW
        HR --> CD
        AW --> CD
        CD -.-x|"CI Gate Rejected"| AW
        AW -.-x|"CI Gate Rejected"| HR
    end

    RUSTC["Standard rustc --edition 2024 -C opt-level=3 -D warnings"]

    UPQ --> P1
    P4 --> WS
    WS --> RUSTC

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class CD zoneA
    class AW zoneB
    class HR zoneC
    class UPQ,P1,P2,P3,P4,RUSTC neutral
```

### G08: Frozen 21-Word LL(1) Grammar Partition and Zero-Overload Lexer-CST Pipeline

- **Source File**: `mmd/G08_frozen_21word_lexer_cst.mmd`
- **Target Documents**: `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`, `docs/guides/AUTHORING_IDIOMATIC_GIFT.md`
- **SSOT Anchor**: `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md + crates/gift-syntax`
- **Caption**: How Gift's frozen 21-word vocabulary (17 global, 2 contextual, 2 loop keywords) flows through the SWAR lexer, deterministic newline ASI state machine, and zero-conflict LL(1)/Pratt parser into a lossless CST.
- **Design Semantics**: Clarifies why Gift requires zero macros, semicolons, or @-annotations while remaining O(N) deterministic to parse and format. Green highlights the frozen 21-word vocabulary partition; blue highlights the linear frontend pipeline; purple highlights lossless tooling outputs.

```mermaid
flowchart LR
    subgraph VOCAB["Frozen 21-Word Vocabulary (Zero Macros · Zero Overloading)"]
        direction TB
        KW17["17 Global Reserved Keywords<br/>type · fn · let · mut · if · else · match<br/>for · while · return · port · always<br/>keep · never · within · pub · use"]
        KW2C["2 Contextual Keywords<br/>in · by"]
        KW2L["2 Loop Control Keywords<br/>break · continue"]
    end

    subgraph PIPE["O(N) Zero-Conflict Frontend Pipeline (gift-syntax)"]
        direction LR
        SWAR["SWAR Byte Lexer<br/>SIMD-Width Scanning<br/>UTF-8 + Span Interning"]
        ASI["Deterministic Newline ASI<br/>Continuation State Machine<br/>Zero Semicolon Noise"]
        PARSE["LL(1) Statement + Pratt Expr<br/>20-Tier Precedence Table<br/>Zero Shift/Reduce Conflicts"]
        CST["Lossless Green/Red CST<br/>Trivia + Exact Byte Spans"]

        SWAR --> ASI --> PARSE --> CST
    end

    FMT["gift fmt (Canonical Formatter)<br/>Idempotent Round-Trip"]
    LOWER["gift-ir Lowering<br/>16B UpqNode + GFTSPAN1"]

    VOCAB --> SWAR
    CST --> FMT
    CST --> LOWER

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:1.5px

    class KW17,KW2C,KW2L zoneA
    class SWAR,ASI,PARSE,CST zoneB
    class FMT,LOWER seam
```

### G09: 5-Axis Negative Capability Lattice (B^5) and Outcome4 Recovery Semilattice

- **Source File**: `mmd/G09_cap_lattice_outcome4.mmd`
- **Target Documents**: `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`, `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`
- **SSOT Anchor**: `spec/02 + spec/03 + crates/gift-typeck + crates/gift-effect`
- **Caption**: Side-by-side algebraic view of Gift's 5-axis negative capability bitmask lattice (pruning ambient authority toward Zone A purity) and the four-state Outcome4 join semilattice (restricting automatic retry strictly to Fail).
- **Design Semantics**: Pairs the static authority lattice (left) with the dynamic failure-recovery semilattice (right). Green marks pure/normal states; blue marks bounded effectful/retryable states; amber marks cooperative cancellation; crimson marks fail-closed halts.

```mermaid
flowchart LR
    subgraph CAP["5-Axis Negative Capability Lattice (B^5 CapMask)"]
        direction TB
        C_FULL["Host Authority (Zone C)<br/>IO | Alloc | Panic | NonDet | ZoneC"]
        C_MID["Managed Workflow (Zone B)<br/>!Panic & !ZoneC<br/>Explicit Effect Rows (by Eff)"]
        C_PURE["Pure Kernel (Zone A)<br/>!IO & !Alloc & !Panic & !NonDet & !ZoneC<br/>Zero Ambient Authority"]

        C_FULL -->|"Capability Pruning (Meet)"| C_MID
        C_MID -->|"Total Purity Lock"| C_PURE
    end

    subgraph OUT4["Outcome4 Recovery Join Semilattice (Ok <= Fail <= Cancel <= Halt)"]
        direction TB
        O_OK["Ok(T)<br/>Normal Completion"]
        O_FAIL["Fail(E)<br/>Domain Error · ONLY Auto-Retryable State"]
        O_CANCEL["Cancel<br/>Structured Cooperative Cancellation<br/>No Automatic Retry"]
        O_HALT["Halt<br/>Invariant / Resource Exhaustion<br/>Fail-Closed Termination"]

        O_OK -->|"Join (lub)"| O_FAIL
        O_FAIL -->|"Join (lub)"| O_CANCEL
        O_CANCEL -->|"Join (lub)"| O_HALT
        O_FAIL -. "Bounded Retry / Backoff" .-> O_OK
    end

    C_MID -. "EffectRow + Outcome4 Composition" .-> O_FAIL
    C_PURE -. "Total Termination (No Cancel/Halt)" .-> O_OK

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef redline fill:#FFEBEE,stroke:#C62828,color:#B71C1C,stroke-width:2px

    class C_PURE,O_OK zoneA
    class C_MID,O_FAIL zoneB
    class C_FULL,O_CANCEL zoneC
    class O_HALT redline
```

## Layer L2 — Compiler Spine, Memory & Zero-Trust TCB Pipeline (G10–G14)

### G10: Single-Spine Compiler Pipeline and Three-Lane Backend Emission

- **Source File**: `mmd/G10_single_spine_pipeline.mmd`
- **Target Documents**: `ARCHITECTURE.md`, `docs/architecture/README.md`, `docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`
- **SSOT Anchor**: `Cargo.toml + crates/gift-ir + crates/gift-codegen + crates/gift-runtime`
- **Caption**: LLVM-style hourglass architecture centered on the deterministic 16B UpqNode SSA spine (101 opcodes, BTreeMap/BTreeSet, K1-K5 12-pass PassManager), fanning out to Tier 1 Direct Bootstrap emitters, Tier 2A Cranelift/Wasm industrial wheels, Tier 2B Ejectable Rust-0, and the UpqVm runtime.
- **Design Semantics**: Supersedes legacy wide ASCII pipeline diagrams. Highlights the single shared IR spine in bold blue, the static/verification/tooling plane in green, and all four execution/emission backends in amber.

```mermaid
flowchart TB
    SRC[".gift Workspace + gift.toml"]

    subgraph FRONT["Frontend & Static Analysis Plane"]
        SYN["gift-syntax<br/>SWAR Lexer · ASI · LL(1) CST"]
        TCK["gift-typeck<br/>JPI5 · B^5 CapMask · Decimal/Unit · Maranget"]
        MEM["gift-mem<br/>PlaceTrie · 64-Loan NLL · 3-State Perceus"]
        EFF["gift-effect<br/>EffectRow · BufLease · Outcome4 · PersistedCps"]
    end

    SPINE["gift-ir Single Spine: UpqModule (16B UpqNode · 101 Opcodes · Deterministic BTreeMap/BTreeSet)<br/>PassManager (K1-K5): IPO -> SCCP/GVN/LICM -> E-Graph -> GCM -> Polyhedral/SLP -> Pettis-Hansen -> ReprSynth -> Structurizer"]

    subgraph BACK["Three-Lane Codegen & Execution Backends"]
        T1["Tier 1: Direct Bootstrap Emitters<br/>ELF64 · PE64 · Mach-O64 · AArch64<br/>RV64 · Wasm-Det · SPIR-V 1.6"]
        T2A["Tier 2A: Industrial Wheels (Default)<br/>Cranelift AOT (cranelift-exe / obj)<br/>wasm-encoder / wasmparser"]
        T2B["Tier 2B: Ejectable Rust-0<br/>9-Pass 3-Zone Rust 2024<br/>giftc bindgen (rust/ts/py/wit)"]
        VM["gift-runtime<br/>UpqVm · GenerationalArena · OsIoHost<br/>StructuredScheduler · c_abi · StdHostBridge"]
    end

    subgraph SIDE["Verification & Developer Plane"]
        V1["gift-verify (Wall 1)<br/>i128 Range · CEGAR Octagon<br/>Nelson-Oppen · AARA LP · GFC3"]
        DX["gift-lsp & gift-ops<br/>GFI2-GUA Early Cutoff · LSP 3.17 / MCP<br/>GFTREC01 · SBOM · DDC · /metrics"]
    end

    SRC --> SYN --> SPINE
    SPINE <--> TCK
    SPINE <--> MEM
    SPINE <--> EFF
    SPINE --> T1
    SPINE --> T2A
    SPINE --> T2B
    SPINE --> VM
    SPINE --> V1
    SPINE --> DX

    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2.5px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:1.5px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:1.5px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class SRC,SYN,TCK,MEM,EFF neutral
    class SPINE zoneB
    class V1,DX zoneA
    class T1,T2A,T2B,VM zoneC
```

### G11: Wall 1 vs. Wall 2 Four-Gate 12-Microkernel Zero-Trust Dataflow and GFC3 Solve/Verify Separation

- **Source File**: `mmd/G11_wall1_wall2_gfc3_dataflow.mmd`
- **Target Documents**: `TRUST_BOUNDARY.md`, `spec/06_VERIFICATION_AND_WALL2_TCB.md`
- **SSOT Anchor**: `TRUST_BOUNDARY.md + spec/06 + tcb/Cargo.toml + check_tcb_sloc.py`
- **Caption**: Zero-trust solve/verify separation: untrusted Wall 1 solvers emit raw GFC3-v1 byte streams while Wall 2 independently re-hashes disk inputs and checks them across four strictly layered gates (max dependency depth = 2) to emit an unforgeable ProfileVerdict.
- **Design Semantics**: Conveys Gift's primary security boundary. Amber marks untrusted Wall 1 solver tiers; crimson marks raw disk inputs re-hashed statelessly by Wall 2; green marks the air-gapped 15-crate Wall 2 TCB with explicit AC-1..AC-6 anti-cycle checkpoints.

```mermaid
flowchart LR
    subgraph W1["Wall 1: Untrusted Solver & Compiler (0 TCB Trust)"]
        S_T1["Tier 1 In-Process (<5ms)<br/>QF_IDL · Packed Octagon (W<=16)<br/>EUF · 2-Rule ADT · AARA LP"]
        S_T2["Tier 2 Out-of-Process Pool<br/>z3 / cvc5 + carcara Alethe Refiner"]
        S_T3["Tier 3 Async CI<br/>Z3 Spacer CHC Invariants"]
        EMIT["GFC3-v1 Raw Serializer<br/>48B Header + 3-Section Linear Stream"]

        S_T1 -->|"Escalate on QF_NIA"| S_T2
        S_T2 -->|"Inductive Invariant"| S_T3
        S_T1 --> EMIT
        S_T2 --> EMIT
        S_T3 --> EMIT
    end

    DISK["Raw Disk Inputs (Re-Hashed by Wall 2)<br/>Zone A UTF-8 Source · Emitted Binary · gift.lock SVD"]

    subgraph W2["Wall 2: Air-Gapped Verifier (15 Crates · 0 External Deps · Max Depth = 2)"]
        G0["Gate 0 (AC-2)<br/>gift-mk-src-za<br/>Independent Zone A Parser"]
        G1["Gate 1 (Tier 0 Core <= 2,000 SLOC)<br/>gift-tcb-core (no_std)<br/>SHA-256 · LRAT · EqChain · I256 Farkas · ANTI_TAUT"]
        G2["Gate 2<br/>gift-mk-memir<br/>Linear Box1 · Perceus · Zero CowFallback"]
        G3["Gate 3 (4 Arch Microkernels)<br/>mach-x86 · mach-a64 · mach-rv64 · mach-wasm"]
        GP["6 Profile Microkernels (On-Demand)<br/>crypto-ct · mpk-x86 · epoch-lens<br/>gpu-spirv · mmio-svd (AC-1) · rtic-srp"]
        MUX["Tier 2: gift-verdict-mux (<= 220 SLOC)<br/>mk_mask: u16 + invoked_ext_mask: u16<br/>Monotonic Evidence Meet (AC-6)"]

        G0 --> G1
        G2 --> G1
        G3 --> G1
        GP --> G1
        G0 --> MUX
        G1 --> MUX
        G2 --> MUX
        G3 --> MUX
        GP --> MUX
    end

    VERDICT["Unforgeable ProfileVerdict<br/>Proven | Dst | Trust | Rejected"]

    EMIT -->|"GFC3-v1 Raw Bytes Only (AC-4)"| G1
    DISK -->|"Stateless Re-Hash (AC-5)"| G0
    DISK --> G3
    DISK --> GP
    MUX --> VERDICT

    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:1.5px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef redline fill:#FFEBEE,stroke:#C62828,color:#B71C1C,stroke-width:2px

    class S_T1,S_T2,S_T3,EMIT zoneC
    class G0,G1,G2,G3,GP,MUX,VERDICT zoneA
    class DISK redline
```

### G12: MVS-2A Three-State Monotonic Perceus rc_word In-Place Reuse State Machine

- **Source File**: `mmd/G12_mvs2a_perceus_state_machine.mmd`
- **Target Documents**: `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`
- **SSOT Anchor**: `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md + crates/gift-mem`
- **Caption**: Exact monotonic lifecycle of Gift's 16-byte object header (rc_word: I64, scoped_freeze_cnt: U16) across thread-local non-atomic RC (rc_word > 0) with O(1) ReuseHit, one-way escaped atomic RC (rc_word < 0), and the permanent frozen absorbing state (rc_word == 0).
- **Design Semantics**: Models lifetime-free memory safety with Rust Book-level visual precision. Green denotes thread-local unique/fast reuse; blue denotes same-thread aliasing; amber denotes one-way atomic escape; purple denotes immortal frozen values.

```mermaid
stateDiagram-v2
    [*] --> LocalUnique : Allocate 16B Header (rc_word = 1, scoped_freeze_cnt = 0)

    state "Thread-Local Non-Atomic RC (rc_word > 0)" as LocalRC {
        LocalUnique : rc_word == 1 (Physically Unique)
        LocalShared : rc_word > 1 (Same-Thread Aliased)

        LocalUnique --> LocalUnique : Mutate / Drop-Reuse [freeze == 0] -> O(1) ReuseHit
        LocalUnique --> LocalShared : Clone (non-atomic rc_word += 1)
        LocalShared --> LocalShared : Clone / Drop (non-atomic +-1, rc_word > 1)
        LocalShared --> LocalUnique : Drop (non-atomic rc_word -= 1 -> 1)
    }

    state "Escaped Atomic RC (rc_word < 0, ref_count = -rc_word)" as AtomicRC {
        EscapedActive : Atomic fetch_sub/add (Relaxed / Release-Acquire)
        EscapedSaturated : rc_word <= RC_ATOMIC_SAT_LIMIT (I_MIN / 2)
        EscapedActive --> EscapedSaturated : Saturation Guard (Immortalize)
    }

    state "Permanent Frozen Absorbing State (rc_word == 0)" as Frozen {
        PureFrozen : PureFrozen(T) / Immortal Read-Only
        PureFrozen --> PureFrozen : Zero-Cost Clone & No-Op Drop
    }

    LocalUnique --> [*] : Drop [rc_word == 1, no reuse] -> Free
    LocalUnique --> EscapedActive : Cross-Thread Send [scoped_freeze_cnt == 0] (One-Way)
    LocalShared --> EscapedActive : Cross-Thread Send [scoped_freeze_cnt == 0] (One-Way)
    LocalRC --> PureFrozen : Freeze / Non-Atomic I_MAX Overflow [PureFrozen(T)]
    EscapedActive --> [*] : Atomic fetch_add -> 0 + Acquire Fence -> Free

    note right of AtomicRC
        Monotonicity Law:
        (<0) MUST NOT revert to (>0)
        (==0) NEVER reverts or frees
        Zone A enforces: never CowClone
    end note

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:2px

    class LocalUnique zoneA
    class LocalShared zoneB
    class EscapedActive,EscapedSaturated zoneC
    class PureFrozen seam
```

### G13: Five-Kernel Algebraic Compression Map (K1-K5 Algorithm Unification)

- **Source File**: `mmd/G13_five_kernel_algebra_map.mmd`
- **Target Documents**: `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`, `docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`
- **SSOT Anchor**: `crates/gift-ir + docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`
- **Caption**: How five reusable algebraic kernels (K1 Monotone Fixpoint, K2 Congruence/Union-Find, K3 Dominator Spine, K4 Interference/Dependency DAG, K5 Linear Verifier/Diff Oracle) subsume 34 core and 24 extended compiler and verification passes.
- **Design Semantics**: Demonstrates Gift's subtractive compiler compression principle: instead of 58 bespoke pass engines, all analyses, optimizations, and verifications reduce to five shared algebraic primitives feeding a unified UpqModule.

```mermaid
flowchart LR
    subgraph KERNELS["Five Shared Algebraic Kernels (K1-K5)"]
        direction TB
        K1["K1: Monotone Lattice Fixpoint<br/>Worklist · Widening / Narrowing"]
        K2["K2: Congruence Closure & Union-Find<br/>E-Graph Equality Saturation"]
        K3["K3: Dominator Tree Spine<br/>SSA Construction · Loop Nesting"]
        K4["K4: Interference & Dependency DAG<br/>Topo Sort · Coloring · Scheduling"]
        K5["K5: Linear Verifier & Diff Oracle<br/>Certificate Check · ddmin Reduction"]
    end

    subgraph ALG["Subsumed Algorithm Universe (34 Core + 24 Extended Passes)"]
        direction TB
        A1["SCCP · i128 Range · CEGAR Octagon<br/>EffectRow · B^5 CapMask · CALM Tiers"]
        A2["GVN · Algebraic Rewrites · EUF<br/>JPI5 Type Unification · Niche Merge"]
        A3["LICM · GCM · Structurizer<br/>PlaceTrie NLL · Perceus Insertion"]
        A4["IPO Inliner · Polyhedral/SLP Vector<br/>RegAlloc · Pettis-Hansen · Module DAG"]
        A5["GFC3-v1 Wall 2 Check · 5-Lane Diff<br/>GFI2-GUA Early Cutoff · MARCO MUS"]
    end

    OUT["Compact, Auditable Compiler Core<br/>Deterministic BTreeMap/BTreeSet Passes"]

    K1 --> A1 --> OUT
    K2 --> A2 --> OUT
    K3 --> A3 --> OUT
    K4 --> A4 --> OUT
    K5 --> A5 --> OUT

    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class K1,K2,K3,K4 zoneB
    class K5,OUT zoneA
    class A1,A2,A3,A4,A5 neutral
```

### G14: IR Lowering, ReprSynth Width Narrowing, and GFTSPAN1 Bidirectional Traceability

- **Source File**: `mmd/G14_ir_gftspan1_traceability.mmd`
- **Target Documents**: `spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`, `docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`, `spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`
- **SSOT Anchor**: `spec/04 + spec/07 + crates/gift-ir + crates/gift-verify`
- **Caption**: Dual-channel compiler traceability: the forward lowering channel narrows high-level domain types via i128 intervals, CEGAR Octagon, and ReprSynth into zero-overhead machine representations, while the reverse 8-byte GFTSPAN1 channel anchors every diagnostic, trap, and GFC3 refutation back to exact .gift source spans.
- **Design Semantics**: Shows how Gift preserves source-level explainability despite aggressive representation erasure. Blue traces forward lowering and width narrowing; green highlights proven bounds/trap erasure; purple traces the compact 8B GFTSPAN1 reverse provenance channel.

```mermaid
flowchart TB
    subgraph FWD["Forward Lowering & Representation Synthesis Channel"]
        direction LR
        F1["Pure .gift Domain Intent<br/>Int · Decimal&lt;S&gt; · Bounded Arrays"]
        F2["Lossless CST -> 16B UpqNode SSA<br/>Explicit Control & Value Edges"]
        F3["i128 Interval + CEGAR Octagon<br/>VerifiedRange & Conservation Bounds"]
        F4["ReprSynth Width Narrowing<br/>u8/u16/i32/i64 Packing · Trap Erasure"]
        F5["Emitted Targets & Proofs<br/>Native ELF/Mach-O · Wasm32 · Rust-0 · GFC3"]

        F1 --> F2 --> F3 --> F4 --> F5
    end

    subgraph REV["Reverse Provenance Channel (8B GFTSPAN1 Side-Table · Zero Hot-Path Overhead)"]
        direction LR
        R3["Failure / Audit Event<br/>GFC3 Refutation · Rust-0 Warning<br/>Runtime Outcome4 / GFTREC01"]
        R2["GFTSPAN1 8B Lookup Table<br/>(file_id: u16, offset: u32, len: u16)<br/>Bijective Node-to-Span Mapping"]
        R1["Exact Source Diagnostic & IDE View<br/>Line/Col Highlight · MARCO MUS<br/>LSP 3.17 Inlay Hints & MCP"]

        R3 --> R2 --> R1
    end

    F2 -. "Emit 8B Span Side-Table" .-> R2
    F5 -. "Anchor Counterexample / Trap" .-> R3
    R1 -. "Actionable Fix to Author / AI" .-> F1

    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneC fill:#FFF3E0,stroke:#E65100,color:#BF360C,stroke-width:2px
    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:2px

    class F1,F2,F4 zoneB
    class F3 zoneA
    class F5 zoneC
    class R1,R2,R3 seam
```
## Flagship L0 / L2 Extensions — Global Domain Closure & MECE Constitution (G29–G30)

### G29: World 10-Industry Zero-Keyword Domain Closure (RFC-004)

- **Source File**: `mmd/G29_world_ten_industry_domains.mmd`
- **Layer**: L0 (Global Domain Entry & Zero-Keyword Proof)
- **Target Documents**: `docs/domains/README.md`, `docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`, `docs/architecture/README.md`
- **SSOT Anchor**: `docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md + docs/domains/README.md + spec/00_CONSTITUTION_AND_BOUNDARIES.md`
- **Caption**: How Gift Core v1.0's frozen 21-word LL(1) surface and existing 15-crate Wall 2 TCB close all ten major computing industries (`D01`–`D10`) with `+0` new global keywords and `+0` Wall 2 TCB SLOC via shared Zone A/B/C primitives and seven reusable cross-domain library abstractions.
- **Design Semantics**: Blue anchors the frozen 21-word language core and 3-zone selective control model; neutral nodes partition all ten mutually exclusive industry domains (`D01`–`D10`); purple highlights the seven shared cross-domain library abstractions (`Dec128`/`Bitemporal`, `HoldLease`, `Phi<T, P>`, `TensorView`, `std.search/analytics/cdc`, `Crdt<S>`, `PageLease`); green highlights zero-expansion reuse of the existing 15-crate Wall 2 TCB.

```mermaid
flowchart TB
    CORE["Gift Core v1.0 Frozen Surface<br/>21-Word LL(1) Grammar (+0 New Global Keywords)<br/>3-Zone Isolation (Zone A &lt;: Zone B &lt;: Zone C)"]

    subgraph DOMAINS["10 MECE Industry Domain Specifications (D01-D10)"]
        direction LR
        D1["D01 Finance & Clearing<br/>D02 Cloud, SaaS & CDC"]
        D2["D03 Crypto, PQC & LangSec<br/>D04 Embedded & Safety-Critical"]
        D3["D05 ERP & Supply Chain<br/>D06 Sci-Compute & AI Tensors"]
        D4["D07 Games, 3D & Audio DSP<br/>D08 Healthcare & MedTech"]
        D5["D09 Telecom, Net & Storage<br/>D10 Local-First, UI & DevTools"]
    end

    subgraph LIBS["7 Reusable Zero-Keyword Library Abstractions"]
        direction LR
        L1["Bitemporal&lt;T&gt; · HoldLease&lt;Q&gt;"]
        L2["Phi&lt;T, Purpose&gt; (Dual Taint)"]
        L3["TensorView&lt;T, R&gt; · Crdt&lt;S&gt;"]
        L4["PageLease&lt;4096&gt; · Search/OLAP/CDC"]
    end

    W2["Existing 15-Crate Wall 2 TCB (+0 Crates · +0 SLOC)<br/>gift-tcb-core · 12 tcb/gift-mk-* · gift-verdict-mux · gift-verifier"]

    CORE --> DOMAINS
    DOMAINS --> LIBS
    LIBS -->|"GFC3-v1 + Existing 4-Gate Microkernels"| W2

    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:2px
    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:1.5px
    classDef neutral fill:#ECEFF1,stroke:#455A64,color:#263238,stroke-width:1.5px

    class CORE zoneB
    class D1,D2,D3,D4,D5 neutral
    class L1,L2,L3,L4 seam
    class W2 zoneA
```

### G30: Dual-Axis MECE Concept Boundary Constitution (RFC-005)

- **Source File**: `mmd/G30_mece_boundary_constitution.mmd`
- **Layer**: L2 (Constitutional Boundary & Architectural Closure)
- **Target Documents**: `docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`, `ARCHITECTURE.md`, `GOVERNANCE.md`
- **SSOT Anchor**: `docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md + spec/machine/ + Cargo.toml`
- **Caption**: Dual-Axis MECE verification architecture enforcing pairwise-disjoint Containing Boundaries (Axis A) and fail-closed Intrinsic Boundaries (Axis B) across all 10 architectural pillars, anchored to machine-readable single sources of truth.
- **Design Semantics**: Purple encodes the two orthogonal MECE axes and single machine-readable SSOT law; blue groups the 10 constitutional pillars (syntax, types/taint, 3-zone seams, memory, effects/recovery, single-spine IR, multi-target backends/wheels, Wall 2/proof tiers, 6-layer runtime/security, and 3-binary toolchain/governance); green denotes the automated CI verification ratchets that reject boundary drift fail-closed.

```mermaid
flowchart TB
    subgraph LAW["RFC-005 Dual-Axis MECE Law"]
        direction LR
        AXA["Axis A: Containing Boundary<br/>Pairwise-Disjoint Sibling Ownership<br/>Zero Overlap · Zero Orphans"]
        AXB["Axis B: Intrinsic Boundary<br/>Total, Fail-Closed Internal Closure<br/>Zero Silent Downgrades"]
        SSOT["Single Machine-Readable SSOT<br/>spec/machine/*.json · Cargo.toml · std/MANIFEST.json"]
    end

    subgraph PILLARS["10 Constitutional Architectural Pillars"]
        direction LR
        P1["P1-P2: 21-Word LL(1) Surface<br/>GiftTy · CapVec5 · Dual Taint"]
        P2["P3-P4: 3-Zone S1-S4 Seams<br/>MVS-2A · InitState · 64-Loan NLL"]
        P3["P5-P6: Outcome4 vs UnwindTier<br/>16B UpqNode · 17 Wire Formats"]
        P4["P7-P8: 4-Tier Wheel Quarantine<br/>Wall 2 0-Dep TCB · T0-T3 Tiers"]
        P5["P9-P10: 6-Layer Runtime Stack<br/>3-Binary Split · LSP/MCP · Docs"]
    end

    GATES["Automated Fail-Closed CI Ratchets<br/>just dag · just sloc · check_clean_spec · check_documentation · axiom-check"]

    LAW --> PILLARS --> GATES

    classDef seam fill:#F3E5F5,stroke:#6A1B9A,color:#4A148C,stroke-width:2px
    classDef zoneB fill:#E3F2FD,stroke:#1565C0,color:#0D47A1,stroke-width:1.5px
    classDef zoneA fill:#E8F5E9,stroke:#2E7D32,color:#1B5E20,stroke-width:2px

    class AXA,AXB,SSOT seam
    class P1,P2,P3,P4,P5 zoneB
    class GATES zoneA
```
