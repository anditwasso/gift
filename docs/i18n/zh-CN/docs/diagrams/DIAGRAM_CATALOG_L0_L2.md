> **语言**: [English](../../../../diagrams/DIAGRAM_CATALOG_L0_L2.md) | **简体中文**

# Gift 开源可视化架构目录（L0–L2：G01–G14、G29–G30）

> **覆盖范围**：完整的 L0（第一印象心智模型与全局领域闭环）、L1（语言与代数）及 L2（编译器、TCB 与 MECE 宪法）Mermaid 架构图目录（`G01`–`G14`、`G29`–`G30`）。
> **兼容性**：Mermaid v10/v11 原生语法；零语法错误；纯英文图内标签；兼顾 GitHub/文档浅色与深色主题的统一 WCAG AA（`>= 4.5:1`）高对比度调色板。
> **源码目录**：`docs/diagrams/mmd/G01_hero_architecture.mmd` 至 `docs/diagrams/mmd/G14_ir_gftspan1_traceability.mmd`，以及旗舰 L0/L2 图表 `mmd/G29_world_ten_industry_domains.mmd` 与 `mmd/G30_mece_boundary_constitution.mmd`。

## 统一学术色彩令牌（浅色 / 深色双兼容）

| 语义角色 | 类令牌 | 填充色 | 描边色 | 文字色 | 对比度 | 用途 |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| **Zone A / 纯内核 / Wall 2 TCB** | `zoneA` | `#E8F5E9` | `#2E7D32` | `#1B5E20` | 7.4:1 | `core_domain`、`gift-tcb-core`、12 微内核、Lean 4 内核、已证明边界 |
| **Zone B / 托管编排 / IR** | `zoneB` | `#E3F2FD` | `#1565C0` | `#0D47A1` | 8.1:1 | `UpqModule`、`gift-ir`、`app_workflow`、前端/分析主干 |
| **Zone C / 不可信边界 / 宿主** | `zoneC` | `#FFF3E0` | `#E65100` | `#BF360C` | 6.2:1 | `host_runtime`、Wall 1 求解器/后端、FFI 端口、逃逸原子引用计数 |
| **安全红线 / 物理气隙 / 停机** | `redline` | `#FFEBEE` | `#C62828` | `#B71C1C` | 6.9:1 | `GFC3-v1` 物理气隙、磁盘原始重哈希、`Outcome4::Halt`、禁止边 |
| **ABI 接缝 / 溯源 / 冻结** | `seam` | `#F3E5F5` | `#6A1B9A` | `#4A148C` | 10.1:1 | 冻结接缝 S1–S5、`GFTSPAN1` 反向通道、`PureFrozen` 状态 |
| **中性 / 流水线 / 入口** | `neutral` | `#ECEFF1` | `#455A64` | `#263238` | 11.4:1 | 源码输入、标准工具链步骤、被归并的 Pass 族 |

## 总索引（L0–L2）

| 编号 | 层级 | 文件 | 图表类型 | 目标文档 |
| :---: | :---: | :--- | :--- | :--- |
| **G01** | L0 | `mmd/G01_hero_architecture.mmd` | `flowchart TB` | `README.md (Top Hero Section)` |
| **G02** | L0 | `mmd/G02_selective_control_tripartition.mmd` | `flowchart LR` | `README.md`、`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md` |
| **G03** | L0 | `mmd/G03_cognitive_tax_quadrant.mmd` | `quadrantChart` | `docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`、`docs/guides/POLYGLOT_MIGRATION.md` |
| **G04** | L0 | `mmd/G04_quickstart_workflow.mmd` | `flowchart LR` | `docs/tutorials/QUICKSTART.md`、`docs/reference/CLI_REFERENCE.md` |
| **G05** | L1 | `mmd/G05_lambda_gua_algebra.mmd` | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md` |
| **G06** | L1 | `mmd/G06_three_zone_antichain_seams.mmd` | `flowchart TB` | `spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`、`docs/adr/ADR-075` |
| **G07** | L1 | `mmd/G07_rust2024_ejectable_workspace.mmd` | `flowchart TB` | `docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`、`docs/adr/ADR-075` |
| **G08** | L1 | `mmd/G08_frozen_21word_lexer_cst.mmd` | `flowchart LR` | `spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`、`docs/guides/AUTHORING_IDIOMATIC_GIFT.md` |
| **G09** | L1 | `mmd/G09_cap_lattice_outcome4.mmd` | `flowchart LR` | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`、`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |
| **G10** | L2 | `mmd/G10_single_spine_pipeline.mmd` | `flowchart TB` | `ARCHITECTURE.md`、`docs/architecture/README.md`、`docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md` |
| **G11** | L2 | `mmd/G11_wall1_wall2_gfc3_dataflow.mmd` | `flowchart LR` | `TRUST_BOUNDARY.md`、`spec/06_VERIFICATION_AND_WALL2_TCB.md` |
| **G12** | L2 | `mmd/G12_mvs2a_perceus_state_machine.mmd` | `stateDiagram-v2` | `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` |
| **G13** | L2 | `mmd/G13_five_kernel_algebra_map.mmd` | `flowchart LR` | `docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`、`docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md` |
| **G14** | L2 | `mmd/G14_ir_gftspan1_traceability.mmd` | `flowchart TB` | `spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`、`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` |
| **G29** | L0 | `mmd/G29_world_ten_industry_domains.mmd` | `flowchart TB` | `docs/domains/README.md`、`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`、`docs/architecture/README.md` |
| **G30** | L2 | `mmd/G30_mece_boundary_constitution.mmd` | `flowchart TB` | `docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`、`ARCHITECTURE.md`、`GOVERNANCE.md` |

## 层级 L0 — 第一印象心智模型（G01–G04）

### G01：Gift 总览架构（单一主干编译器、双墙 TCB 与 96 模块 Lean 4 内核）

- **源文件**：`mmd/G01_hero_architecture.mmd`
- **目标文档**：`README.md (Top Hero Section)`
- **SSOT 锚点**：`Cargo.toml + BOUNDARY_MANIFEST.json + proofs/lean4`
- **图注**：端到端 Gift 架构：21 词 LL(1) 表面通过 12 个 crate 的不可信编译器与运行时（Wall 1）降级，跨越纯字节流 `GFC3-v1` 物理气隙进入 15 个 crate 的零依赖验证器孤岛（Wall 2），并由 96 模块 Lean 4.36.0 形式化内核交叉核验。
- **设计语义**：为开源访客建立首要的 10 秒心智模型。蓝色节点表示不可信的 Wall 1 编译器/IR/运行时平面；深红色表示零共享 crate 的纯字节流 `GFC3-v1` 物理气隙；绿色表示物理隔离的 Wall 2 TCB（`<=2,000` SLOC 核心 + 12 个互不依赖微内核 + `<=220` SLOC 裁决多路复用器）与 Lean 4 形式化证明内核。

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

### G02：30 秒心智模型与选择性控制三分法

- **源文件**：`mmd/G02_selective_control_tripartition.mmd`
- **目标文档**：`README.md`、`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`
- **SSOT 锚点**：`spec/00_CONSTITUTION_AND_BOUNDARIES.md + proofs/lean4`
- **图注**：选择性控制（Selective Control）将不可约的人类领域意图（分区 A）与零熵的编译器推导机器表示（分区 B）以及显式、默认失败关闭的开放世界边界（分区 C）正交分离。
- **设计语义**：无需大段表格即可直观呈现 Gift 的核心哲学。绿色编码分区 A（人类意图）；蓝色编码分区 B1–B3（满足 `H(repr|AST)=0` 的确定性机器推导）；琥珀色编码分区 C（不可判定数学、宿主 OS/FFI 与分布式故障），汇入单调证据下确界。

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

### G03：选择性控制 vs. 传统语言认知税象限图

- **源文件**：`mmd/G03_cognitive_tax_quadrant.mmd`
- **目标文档**：`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`、`docs/guides/POLYGLOT_MIGRATION.md`
- **SSOT 锚点**：`docs/concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md + spec/00`
- **图注**：在手动表示/内存税（X 轴）与静态/形式化验证深度（Y 轴）二维空间中，Gift 相对于主流系统级语言、应用级语言与证明语言的位置对比。
- **设计语义**：使用 Mermaid 原生 `quadrantChart` 与高对比度学术色板，突出 Gift 为何瞄准左上角帕累托前沿（极低的手动表示税与深厚的静态及证书保障兼得）。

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

### G04：5 分钟快速上手开发者工作流

- **源文件**：`mmd/G04_quickstart_workflow.mmd`
- **目标文档**：`docs/tutorials/QUICKSTART.md`、`docs/reference/CLI_REFERENCE.md`
- **SSOT 锚点**：`crates/giftc + crates/gift-verifier + examples/v1_showcase (7 Showcases)`
- **图注**：端到端 5 分钟开发者工作流，将六项核心 `giftc` 动作（`check`、`run`、`inspect`、`build`、`verify`、`eject`）与独立的 Wall 2 `gift-verifier` 二进制及全部 7 个旗舰示例入口串联起来。
- **设计语义**：引导新用户按具体命令序列从源码入口直达已验证的原生二进制或可弹出的 Rust 2024 工作区。蓝色表示 Wall 1 CLI 阶段；绿色表示独立 Wall 2 验证；琥珀色表示部署与弹出产物。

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

## 层级 L1 — 语言、代数与隔离边界（G05–G09）

### G05：4+1 正交母代数（`lambda_GUA`）与三条规范桥接定律

- **源文件**：`mmd/G05_lambda_gua_algebra.mmd`
- **目标文档**：`spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`
- **SSOT 锚点**：`spec/00_CONSTITUTION_AND_BOUNDARIES.md + proofs/lean4/Gift/V1`
- **图注**：Gift 4+1 正交母代数的可交换结构：四个计算维度（`Q_comonad`、`I_Oct`、`E_(<=k,<=t)`、`T_epoch`）通过三条规范桥接定律（`Phi`、`lambda_{q,e}`、`V_t`）耦合，并经元级证明/可观测性边界 `Ref_(K,pi)` 投影输出。
- **设计语义**：将形式化 LaTeX 规范转化为直观可读的可交换架构图。蓝色表示四个正交计算代数；绿色表示元级证书投影与 Wall 2 线性验证器。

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

### G06：三区制反链格（`Z_A <: Z_B <: Z_C`）与冻结 ABI 接缝 S1–S5

- **源文件**：`mmd/G06_three_zone_antichain_seams.mmd`
- **目标文档**：`spec/00_CONSTITUTION_AND_BOUNDARIES.md`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`、`docs/adr/ADR-075`
- **SSOT 锚点**：`spec/00 + spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md + ADR-075`
- **图注**：严格强制向下依赖（Zone C -> Zone B -> Zone A）的物理防滑移拓扑、红线标注的禁止反向导入，以及五条冻结 ABI 接缝（从 `S1 GFPORT1` 到 `S5 GFABI1/Host Bridge`）。
- **设计语义**：用语义色区分三层安全/纯度区域（绿色 Zone A、蓝色 Zone B、琥珀色 Zone C）与紫色冻结 ABI 接缝。带叉虚线边显式标出编译期与 CI 强制拒绝的依赖禁区。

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

### G07：可弹出 Rust 2024 三区制工作区隔离

- **源文件**：`mmd/G07_rust2024_ejectable_workspace.mmd`
- **目标文档**：`docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`、`docs/adr/ADR-075`
- **SSOT 锚点**：`crates/gift-codegen/src/rust_backend.rs + ADR-075`
- **图注**：Stage 6A 9-Pass Rust-0 发射主干，生成 100% `#![forbid(unsafe_code)]` 的独立 Rust 2024 工作区，严格保持三区 crate 边界（`core_domain <- app_workflow <- host_runtime`），零 Gift 编译器依赖。
- **设计语义**：以空间防火墙视图替代线性文本列表，同时展示 9-Pass 优化/审计流水线（含 `R01-R16` `10,000 bps` 门禁）及交由标准 `rustc` 编译的弹出 Cargo 工作区。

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

### G08：冻结 21 词 LL(1) 文法划分与零重载词法器-CST 流水线

- **源文件**：`mmd/G08_frozen_21word_lexer_cst.mmd`
- **目标文档**：`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`、`docs/guides/AUTHORING_IDIOMATIC_GIFT.md`
- **SSOT 锚点**：`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md + crates/gift-syntax`
- **图注**：Gift 冻结的 21 词词表（17 个全局、2 个上下文、2 个循环关键字）如何经由 SWAR 词法器、确定性换行 ASI 状态机与零冲突 LL(1)/Pratt 解析器流入无损 CST。
- **设计语义**：阐明 Gift 为何无需宏、分号或 `@` 注解即可保持 $O(N)$ 确定性解析与格式化。绿色突出 21 词冻结词表划分；蓝色表示线性前端流水线；紫色表示无损工具链输出。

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

### G09：5 轴负能力格（`B^5`）与 `Outcome4` 四态结果模型恢复半格

- **源文件**：`mmd/G09_cap_lattice_outcome4.mmd`
- **目标文档**：`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`、`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`
- **SSOT 锚点**：`spec/02 + spec/03 + crates/gift-typeck + crates/gift-effect`
- **图注**：左侧展示收敛至 Zone A 纯度的 5 轴负能力位掩码格，右侧展示四态 `Outcome4` 四态结果模型并半格（将自动重试严格限定于 `Fail`）。
- **设计语义**：将静态权限格（左）与动态故障恢复半格（右）并排对比。绿色标示纯/正常状态；蓝色标示有界效应/可重试状态；琥珀色标示协作取消；深红色标示默认失败关闭的停机。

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

## 层级 L2 — 编译器主干、内存与零信任 TCB 流水线（G10–G14）

### G10：单一主干（Single-Spine）编译器流水线与三通道后端发射

- **源文件**：`mmd/G10_single_spine_pipeline.mmd`
- **目标文档**：`ARCHITECTURE.md`、`docs/architecture/README.md`、`docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`
- **SSOT 锚点**：`Cargo.toml + crates/gift-ir + crates/gift-codegen + crates/gift-runtime`
- **图注**：以确定性 16B `UpqNode` SSA 主干（101 操作码、`BTreeMap`/`BTreeSet`、K1–K5 12-Pass `PassManager`）为中心的 LLVM 风格沙漏架构，向下扇出至 Tier 1 直接自举发射器、Tier 2A Cranelift/Wasm 工业轮子、Tier 2B 可弹出 Rust-0 极简可审计子集与 `UpqVm` 确定性虚拟机运行时。
- **设计语义**：取代过宽的传统 ASCII 流水线图。加粗蓝色突出单一共享 IR 主干；绿色标示静态分析/验证/工具链平面；琥珀色标示全部四类执行与发射后端。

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

### G11：Wall 1 vs. Wall 2 四门禁 12 微内核零信任数据流与 GFC3 求解/验证分离

- **源文件**：`mmd/G11_wall1_wall2_gfc3_dataflow.mmd`
- **目标文档**：`TRUST_BOUNDARY.md`、`spec/06_VERIFICATION_AND_WALL2_TCB.md`
- **SSOT 锚点**：`TRUST_BOUNDARY.md + spec/06 + tcb/Cargo.toml + check_tcb_sloc.py`
- **图注**：零信任求解/验证分离：不可信的 Wall 1 求解器仅输出原始 `GFC3-v1` 字节流，而 Wall 2 独立对磁盘输入重哈希，并跨越四个严格分层的门禁（最大依赖深度 = 2）核验后输出不可伪造的 `ProfileVerdict`。
- **设计语义**：直观传达 Gift 的首要安全边界。琥珀色标示不可信 Wall 1 求解器层级；深红色标示由 Wall 2 无状态重哈希的磁盘原始输入；绿色标示物理隔离的 15-crate Wall 2 TCB 及 `AC-1..AC-6` 防循环检查点。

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

### G12：MVS-2a 可变值语义内存模型三态单调 Perceus `rc_word` 原地复用状态机

- **源文件**：`mmd/G12_mvs2a_perceus_state_machine.mmd`
- **目标文档**：`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`
- **SSOT 锚点**：`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md + crates/gift-mem`
- **图注**：Gift 16 字节对象头（`rc_word: I64`、`scoped_freeze_cnt: U16`）在线程局部非原子 RC（`rc_word > 0`，支持 $O(1)$ `ReuseHit`）、单向逃逸原子 RC（`rc_word < 0`）与永久冻结吸收态（`rc_word == 0`）之间的精确单调生命周期。
- **设计语义**：以精密的状态机视图刻画无生命周期标注的内存安全。绿色表示线程局部唯一/快速复用；蓝色表示同线程别名共享；琥珀色表示单向原子逃逸；紫色表示不朽冻结态。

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

### G13：五内核代数压缩映射（K1–K5 算法统合）

- **源文件**：`mmd/G13_five_kernel_algebra_map.mmd`
- **目标文档**：`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`、`docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`
- **SSOT 锚点**：`crates/gift-ir + docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`
- **图注**：五个可复用的代数内核（K1 单调不动点、K2 同余/并查集、K3 支配树主干、K4 干涉/依赖 DAG、K5 线性验证器/差分预言机）如何统合归并 34 个核心 Pass 与 24 个扩展编译/验证 Pass。
- **设计语义**：展示 Gift 的减法式编译器压缩原则：全部静态分析、优化与验证均可归约到五个共享代数原语之上，而非维护 58 套孤立引擎。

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

### G14：IR 降级、`ReprSynth` 位宽缩窄与 `GFTSPAN1` 双向溯源

- **源文件**：`mmd/G14_ir_gftspan1_traceability.mmd`
- **目标文档**：`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`、`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`
- **SSOT 锚点**：`spec/04 + spec/07 + crates/gift-ir + crates/gift-verify`
- **图注**：双通道编译器可溯源性：前向降级通道经由 `i128` 区间、CEGAR 八边形与 `ReprSynth` 将高层领域类型缩窄为零开销机器表示，而反向 8 字节 `GFTSPAN1` 通道则将每一条诊断、陷阱与 `GFC3` 反驳精确锚定回 `.gift` 源码跨度。
- **设计语义**：展示 Gift 如何在激进的表示擦除下依然保持源码级可解释性。蓝色追踪前向降级与位宽缩窄；绿色突出已证明边界与陷阱擦除；紫色追踪紧凑的 8B `GFTSPAN1` 反向溯源通道。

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

## 旗舰 L0 / L2 扩展 — 全局领域闭环与 MECE 宪法（G29–G30）

### G29：世界十大行业零关键字领域闭环（RFC-004）

- **源文件**：`mmd/G29_world_ten_industry_domains.mmd`
- **层级**：L0（全局领域入口与零关键字证明）
- **目标文档**：`docs/domains/README.md`、`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`、`docs/architecture/README.md`
- **SSOT 锚点**：`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md + docs/domains/README.md + spec/00_CONSTITUTION_AND_BOUNDARIES.md`
- **图注**：Gift Core v1.0 冻结的 21 词 LL(1) 表面与既有 15-crate Wall 2 TCB 如何通过共享的 Zone A/B/C 原语与七项可复用跨领域库抽象，以 `+0` 新增全局关键字与 `+0` Wall 2 TCB SLOC 完成十大主流计算行业（`D01`–`D10`）闭环。
- **设计语义**：蓝色锚定冻结 21 词语言核心与三区制选择性控制模型；中性节点划分全部十个互不相交的行业领域（`D01`–`D10`）；紫色突出七项共享跨领域库抽象；绿色突出对既有 15-crate Wall 2 TCB 的零扩张复用。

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

### G30：双轴 MECE 概念边界宪法（RFC-005）

- **源文件**：`mmd/G30_mece_boundary_constitution.mmd`
- **层级**：L2（宪法级边界与架构闭环）
- **目标文档**：`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`、`ARCHITECTURE.md`、`GOVERNANCE.md`
- **SSOT 锚点**：`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md + spec/machine/ + Cargo.toml`
- **图注**：双轴 MECE 验证架构，在全部 10 大架构支柱上强制执行两两不相交的外延包容边界（A 轴）与默认失败关闭的内涵封闭边界（B 轴），并锚定至机器可读的单一事实来源。
- **设计语义**：紫色编码两条正交 MECE 轴与单一机器可读 SSOT 定律；蓝色汇总 10 大宪法支柱；绿色标示默认失败关闭拒绝边界漂移的自动化 CI 棘轮门禁。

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
