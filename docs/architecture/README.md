# Gift 编译器、执行与独立验证架构总图（ISO 42010 Architecture Atlas）

本页是 **Plane 3 架构视点总图**，将端到端编译/运行时数据流与隔离边界串接为单一权威导览。语言规范以 [Clean Spec v1.0](../../spec/README.md) 为准，工作区边界与依赖闭包见[根架构](../../ARCHITECTURE.md)，实测 Crate/SLOC/CLI 清单由[实时系统快照](../generated/SYSTEM_SNAPSHOT.md)投影，完整门禁入口见 [`scripts/README.md`](../../scripts/README.md)。

---

## 1. 端到端 Star-11 编译管线与双墙信任边界

```text
  [.gift Source (21-word LL(1), Zero @/; / /* */)]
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
  [gift-codegen]                 [gift-runtime]                 [gift-verify (Wall 1)]     [gift-lsp / gift-ops]
  • Tier 1 Direct (7 targets)    • UpqVm (deny-by-default       • range_cert (i128 +       • GFI2-GUA early cutoff
  • Tier 2A Cranelift + Wasm       CapabilityGate)                CEGAR Octagon)           • LSP 3.17 & MCP stdio
  • Tier 2B Rust-0 (9-pass,      • SimRuntime (GFTREC01)        • Nelson-Oppen + AARA LP   • MVS, GFCAS2, DDC, SBOM
    3-Zone, R01-R16 10,000bps)   • --verify-diff + ddmin        • MARCO MUS + GFC3 emit
        │                                                             │
        └──────────────(Untrusted Artifact + GFC3-v1 Cert)────────────┘
 ══════════════════════════════ WALL 1 / WALL 2 AIR-GAP (0 External Deps) ══════════════════════════════
                                        │
                                        ▼
  [Wall 2 TCB Island (`15` crates, `#![forbid(unsafe_code)]`, `#![no_std]` libs)]
  • Gate 1: gift-tcb-core (GFC3-v1 + I256 + SHA-256, <= 2,000 SLOC)
  • Gates 2–4: 12 × tcb/gift-mk-* microkernels (<= 450 SLOC each) + gift-verdict-mux (<= 220 SLOC)
  • Standalone CLI: bin/gift-verifier (<= 400 SLOC)
```

---

## 2. 编译、执行与跨切核心路径

| 管线阶段 / 职责 | 输入 -> 输出变换 | 现行权威入口与证据边界 |
| :--- | :--- | :--- |
| **前端与语义检查** | `.gift` 源码 -> Token / 无损 CST -> `UpqModule` -> 类型、借用与效应静态检查 | [`compile_frontend`](../../bin/giftc/src/main.rs) · [词法与文法](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [意图与表述分离](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) |
| **中端共享核与优化** | 已检 `UpqModule` -> 确定性支配树/格/同余闭合/GCM/向量化/布局优化 IR | [双轨后端与 PassManager](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [4+1 母代数与 5 大共享核](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [95 算法全景总账](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **VM 执行与差分预言机** | `UpqModule` -> 确定性 `UpqVm` 执行结果；`--verify-diff` 比对优化前后输出（`100,000` 步预算） | [CLI 当前行为](../reference/CLI_REFERENCE.md#giftc-commands) · [因果验证与 16 单元证明矩阵](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) |
| **多目标原生与字节码发射** | 优化后 `UpqModule` -> Direct-IR 7 目标 / Cranelift ELF 对象 / 4 语言 `bindgen` | [构建目标](../reference/CLI_REFERENCE.md#build-targets) · [6 大目标统一代码生成标准](MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) |
| **Rust-0 与三区工作区弹射** | `UpqModule` + Wall 1 `VerifiedRange` -> 单文件 `rust0` 或三区无环工作区 (`core_domain` / `app_workflow` / `host_runtime`) | [Rust-0 标准与实机边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [渐近复杂度与 Zone C 21/21 轮子](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [可判定性与 HIR-01..09](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **独立 Wall 2 TCB 验证** | 候选 `GFC3-v1` 证书 + 工件 SHA-256 -> 独立 Gate 1 核验 verdict；微核覆盖各自单元测试与 `--self-test` | [信任边界](../../TRUST_BOUNDARY.md) · [全链路 Gate 2–4 接线缺口](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) |
| **编辑服务、运维与发布** | 源码/查询 -> LSP/MCP 诊断与 `inspect` 摘要；`gift-ops` 样例核验与私钥签发发布资产 | [测试、诊断与 IDE 指南](../guides/TESTING_AND_DIAGNOSTICS.md) · [安全运维指南](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) · [发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure) |

---

## 3. ISO 42010 利益相关方视点路由

| 利益相关方 / 工程关切 | 关注的核心问题 | 首选 Plane 3 架构规范 & 证据权威 |
| :--- | :--- | :--- |
| **语言架构师与规范作者** | 人类意图与机器表述如何正交切分？哪些决策绝不能静默自动化？ | [`PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) (`HIR-01`–`HIR-09`) |
| **中端优化与算法工程师** | 哪些pass复用同一代数核？`#001`–`#095` 各归属哪个模块与复杂度边界？ | [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) |
| **后端与 Rust-0 代码生成工程师** | Tier 1/2A/2B 如何分层？`R01`–`R16`、`R-01`–`R-03` 与 21/21 Zone C 轮子如何门控？ | [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [`MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) · [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) |
| **安全审计员与验证工程师** | Wall 1 与 Wall 2 如何物理隔离？L1/L2/L3 证据边界与形式化定理在哪？ | [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) |
| **系统集成与运维工程师** | 27 Crate 依赖图、CLI 表面、恢复验收与历史视图如何溯源？ | [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md) · [运维与恢复](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) · [历史视图清单](../archive/README.md#retired-file-inventory) |

---

## 4. 跨视点建模与取证纪律

每个视点必须显式声明关切、语义实体与证据边界（历史静态 DOT/Mermaid/SVG/SysML/PNML/PLCopen 图谱归档于 [`docs/archive/README.md`](../archive/README.md#retired-file-inventory)）：

- **实体与边不混层**：系统上下文、模块源码依赖、Cargo Crate DAG、运行进程拓扑各有独立节点与边类型；调用边源自解析符号，控制流边源自块终结指令，部署边必须由真实配置与读回确认。
- **行为与恢复属性保留**：重建状态机、序列或补偿视图时，显式保留守卫条件、超时预算、幂等键、补偿次序、资源上限与故障假设。
- **四类证据不可混称**：Clean Spec 规范语义、Lean L1 抽象模型、真实执行/回放轨迹、独立 Wall 2 工件验真各自归属对应的权威入口。

[文档门户](../README.md) · [架构决策目录](../adr/README.md) · [Lean 定理索引](../../proofs/THEOREM_INDEX.md)
