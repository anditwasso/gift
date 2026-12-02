> **语言**: [English](../../../../architecture/README.md) | **简体中文**

# Gift 编译器、运行时、行业域与独立验证架构总图（ISO 42010 Architecture Atlas）

本页是 **Plane 3 架构视点总图**，将端到端编译管线、6 层无环运行时栈、3-Binary 切分、4 层轮子隔离、统一 `T0`–`T3` 证明层级与 10 大行业零关键词域架构串接为单一权威导览。语言规范以 [Clean Spec v1.0](../../spec/README.md) 为准，工作区边界与依赖闭包见[根架构](../../ARCHITECTURE.md)，安全威胁模型见[安全与威胁模型参考](../reference/SECURITY_AND_THREAT_MODEL.md)，实测 Crate/SLOC/CLI 清单由[实时系统快照](../generated/SYSTEM_SNAPSHOT.md)投影，完整门禁入口见 [`scripts/README.md`](../../scripts/README.md)。

## 1. 端到端 27-Crate 编译管线、6 层运行时栈与双墙信任边界

```text
  [.gift Source (21-word LL(1), Zero @/; / /* */ · 10 Industries D01-D10, +0 Keywords)]
        │
        ▼  gift-syntax (SWAR Lexer + AsiMachine + Pratt/LL(1) + CST + Lowering)
  [UpqModule: 128-bit (16B) UpqNode SSA Spine, 101 Opcodes, BTreeMap/BTreeSet]
        │
        ├──► gift-typeck (HM/Jpi5 + B^5 CapMask + Decimal<S>/unit + Maranget + Tarjan SCC)
        ├──► gift-mem    (PlaceTrie + 64-loan NLL + 3-state Perceus + Bounded collections)
        ├──► gift-effect (EffectRow + BufLease DMA + Outcome4 + R1..R8 + PersistedCps/CALM)
        │
        ▼  gift-ir Middle-End (unified_kernel + PassManager: IPO -> SCCP/GVN/LICM -> E-Graph -> GCM -> Polyhedral/SLP -> Pettis-Hansen -> ReprSynth -> Structurizer)
        │
        ├──────────────────────────────┬──────────────────────────────┬──────────────────────────┐
        ▼                              ▼                              ▼                          ▼
  [gift-codegen · 4-Tier Wheels] [gift-runtime · 6-Layer Stack] [gift-verify (Wall 1)]     [gift-lsp / gift-ops]
  • Tier 1 Direct (7 targets)    • L0: gift-secret-mem / ffi    • range_cert (i128 +       • GFI2-GUA / PRIV / SRC
  • Tier 2A Cranelift + Wasm     • L1: Arena/SecretArena/Sched    CEGAR Octagon)           • LSP 3.17 & 8-tool MCP
  • Tier 2B Rust-0 (9-pass,      • L2: OsKernelHost 13-bit Cap  • Nelson-Oppen + AARA LP   • MVS, GFCAS2, 6-Way DDC
    3-Zone, R01-R16 10,000bps)   • L3: StdHostBridge (58 std.*) • MARCO MUS + GFC3 emit    • PITR, SPDX/CDX SBOM
  • Tier 3 Zone C 21/21 wheels   • L4: UpqVm + NativeHostABI                               • 3-Binary: giftc |
                                 • L5: SimHost/Jepsen/Oracle                                 gift-verifier | gift-ops
        │                                                             │
        └──────────────(Untrusted Artifact + GFC3-v1 Cert)────────────┘
 ══════════════════════════════ WALL 1 / WALL 2 AIR-GAP (0 External Deps) ══════════════════════════════
                                        │
                                        ▼
  [Tier 0 · Wall 2 TCB Island (`15` crates, `#![forbid(unsafe_code)]`, `#![no_std]` libs, 0 src/ tests)]
  • Gate 1: gift-tcb-core (GFC3-v1 + I256 + SHA-256, <= 2,000 SLOC)
  • Gates 2–4: 12 × tcb/gift-mk-* microkernels (<= 450 SLOC each) + gift-verdict-mux (<= 220 SLOC)
  • Standalone CLI: bin/gift-verifier (<= 400 SLOC, all 4 gates externally invocable)
```

## 2. 编译、执行与跨切核心路径

| 管线阶段 / 职责 | 输入 -> 输出变换 | 现行权威入口与证据边界 |
| :--- | :--- | :--- |
| **前端与语义检查** | `.gift` 源码 -> Token / 无损 CST -> `UpqModule` -> 类型、借用与效应静态检查 | [`compile_frontend`](../../../../../bin/giftc/src/main.rs) · [词法与文法](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [意图与表述分离](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) |
| **中端共享核与优化** | 已检 `UpqModule` -> 确定性支配树/格/同余闭合/GCM/向量化/布局优化 IR | [双轨后端与 4 层轮子隔离](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [4+1 母代数与 5 大共享核](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [95 算法全景总账](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **6 层运行时栈与差分预言机** | `UpqModule` -> L0–L5 无环运行时执行与能力沙箱；`--verify-diff` 捕获 `Return`/`Trap` 终端态与步数等价 | [安全与威胁模型参考](../reference/SECURITY_AND_THREAT_MODEL.md) · [CLI 当前行为](../reference/CLI_REFERENCE.md#giftc-commands) · [因果验证与证明矩阵](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) |
| **多目标原生与字节码发射** | 优化后 `UpqModule` -> Direct-IR 7 目标 / Cranelift ELF 对象 / 4 语言 `bindgen` | [构建目标](../reference/CLI_REFERENCE.md#build-targets) · [6 大目标统一代码生成标准](MULTI_TARGET_CODEGEN_STANDARD.md) |
| **Rust-0 与三区工作区弹射** | `UpqModule` + Wall 1 `VerifiedRange` -> 单文件 `rust0` 或三区无环工作区 (`core_domain` / `app_workflow` / `host_runtime`) | [Rust-0 标准与实机边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [渐近复杂度与 Zone C 21/21 轮子](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [可判定性与 HIR-01..09](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **独立 Wall 2 TCB 验证（`T0`–`T3`）** | 候选 `GFC3-v1` 证书 + 工件 SHA-256 -> `gift-verifier` 独立核验；`T0` 常量对齐 / `T1` Lean 抽象模型 / `T2` 工件验真 / `T2.5` 跨提取 / `T3` 认证提取 | [信任边界](../../TRUST_BOUNDARY.md) · [自举与信任边界策略](BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [全链路 Gate 2–4 接线缺口](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) |
| **3-Binary 编辑、运维与发布** | `giftc`（开发/构建/LSP 3.17/8 工具 MCP 2.0/本地 `pkg`）· `gift-verifier`（Wall 2 终审）· `gift-ops`（6 路 DDC/PITR/SBOM/探针/回放） | [测试、诊断与 IDE 指南](../guides/TESTING_AND_DIAGNOSTICS.md) · [安全运维指南](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure) |
| **10 大行业零关键词域架构（`D01`–`D10`）** | 金融清算、云原生、安全/PQC、嵌入式/车规、ERP/供应链、科学/AI、游戏/DSP、医疗合规、网络/存储引擎、本地优先/UI/Wasm/工具链 | [10 大行业域架构总图（`docs/domains/README.md`）](../domains/README.md)（`+0` 全局关键词、`+0` Wall 2 SLOC） |

## 3. ISO 42010 利益相关方视点路由

| 利益相关方 / 工程关切 | 关注的核心问题 | 首选 Plane 3 架构规范 & 证据权威 |
| :--- | :--- | :--- |
| **语言架构师与规范作者** | 人类意图与机器表述如何正交切分？哪些决策绝不能静默自动化？ | [`PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) (`HIR-01`–`HIR-09`) |
| **中端优化与算法工程师** | 哪些 pass 复用同一代数核？`#001`–`#095` 各归属哪个模块与复杂度边界？ | [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **后端与 Rust-0 代码生成工程师** | 4 层轮子隔离如何分层？`R01`–`R16`、`R-01`–`R-03` 与 21/21 Zone C 轮子如何门控？ | [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md) · [Rust-0 代码生成标准](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) |
| **安全审计员与验证工程师** | Wall 1 与 Wall 2 如何物理隔离？6 层运行时栈、双污点格与 `T0`–`T3` 证明层级在哪？ | [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) |
| **行业应用架构师（`D01`–`D10`）** | 10 大行业如何在 `+0` 全局关键词与 `+0` Wall 2 膨胀下映射到三区原语？ | [`docs/domains/README.md`](../domains/README.md) · [`WASM_PLAYGROUND_G1_SPEC.md`](WASM_PLAYGROUND_G1_SPEC.md) |
| **系统集成与运维工程师** | 27 Crate 依赖图、3-Binary 表面、恢复验收与历史视图如何溯源？ | [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md) · [运维与恢复](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-生产恢复与优雅停机签收) · [历史视图清单](../archive/README.md#retired-file-inventory) |

## 4. 跨视点建模与取证纪律

每个视点必须显式声明关切、语义实体与证据边界（历史静态 DOT/Mermaid/SVG/SysML/PNML/PLCopen 图谱归档于 [`docs/archive/README.md`](../archive/README.md#retired-file-inventory)）：

- **实体与边不混层**：系统上下文、模块源码依赖、Cargo Crate DAG、6 层运行时栈与运行进程拓扑各有独立节点与边类型；调用边源自解析符号，控制流边源自块终结指令，部署边必须由真实配置与读回确认。
- **行为与恢复属性保留**：重建状态机、序列或补偿视图时，显式保留守卫条件、超时预算、幂等键、补偿次序、资源上限与故障假设。
- **统一 `T0`–`T3` 证据层级不可混称**：`T0` 线协议常量逐字节对齐、`T1` Lean 4 抽象模型证明、`T2` 独立 Wall 2 工件验真与差分预言机、`T2.5` Rust-to-Lean 跨提取对照、`T3` 端到端机械认证精化各自归属对应权威入口，严禁越级宣称。

[文档门户](../README.md) · [10 大行业域架构](../domains/README.md) · [架构决策目录](../adr/README.md) · [Lean 定理索引](../../proofs/THEOREM_INDEX.md)
