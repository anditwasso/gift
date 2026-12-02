> **语言**: [English](../../../../../spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 附录 C · 历史基线提交（prior baseline commit）实盘差距审计与现行验证状态对照

本附录保留对历史只读基线仓（prior baseline commit，14 Crate、624 `.rs` / `504,749 LOC` + 81 `.lean` / `30,823 LOC` 0 `sorry`）的实盘差距审计锚点，并与当前已完成验证的仓库实盘状态进行对照（详细执行计划见 [09 号工作区与执行计划](../09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) §7，当前遗留工程缺口见 [`OPEN_GAPS.md`](../../OPEN_GAPS.md)）。

## 1. 当前验证仓库实盘状态快照

相较于历史基线提交（prior baseline commit），当前双墙工作区已落地并验证以下实盘基线：

| 维度 | 历史基线（prior baseline commit） | 当前已验证仓库状态 | 备注与诚实边界 |
| :--- | :--- | :--- | :--- |
| **Rust 工作区拓扑** | 14 Crate（Wall 2 依赖 `syn`/`sha2`） | **27 个 Rust Crate**（11 核心编译/运行时/LSP/运维 + 13 零外部依赖 Wall 2 TCB + 3 CLI） | 全员入口 `#![forbid(unsafe_code)]`；Wall 2 保持 0 外部依赖与物理气隙 |
| **自动化测试套件** | 局部基线测试 | **911 / 911 测试全部通过** | 覆盖词法、类型、MemIR、代码生成、差分预言机与 Wall 2 微核 |
| **核心与形式化规范** | 草案与分散文档 | **14 份 Clean Spec + POPL 形式化规范** | 单一真源（`spec/`）配机读清单与静态一致性检查 |
| **行业域架构规范** | 0 份 | **10 份全行业域架构规范**（`docs/domains/D01..D10`） | 零新增全局关键字、零 Wall 2 TCB 膨胀 |
| **Lean 4 形式化证明** | 81 `.lean` 文件（L1 抽象模型） | **96 个 Lean 4 文件 / 1,775 条公开定理**（0 `sorry`、0 自定义 `axiom`） | 覆盖 Level 1 抽象模型 + Level 2 线协议/IR 精化 + T0 常量比对；Level 3 Rust 源码机械提取仍记入 `OPEN_GAPS.md` |

## 2. 历史基线 `GAP-P0-1`..`GAP-P0-8` 审计锚点与 `S1`–`S6` 止血对照

| 差距编号 | 历史基线（prior baseline commit）实盘问题 | 对应 `S1`–`S6` 止血动作与当前进展 |
| :--- | :--- | :--- |
| **`GAP-P0-1`** | **假 SMT 证明**：`gift-v1-frontend/.../smt_portfolio.rs:84-289` 未启动 Z3/cvc5 且伪造 `GFC1-V2-ALETHE`；`gift-verifier/src/smt_worker_pool/subprocess.rs` 已有真实子进程池未接入 | `S3`：已切断伪造分支并确立 `GFC3-v1 Raw` 独立验真格式；完整任意源码契约的 SMT VC 降级仍在 `OPEN_GAPS.md`（`GAP-V3-01`）持续收敛 |
| **`GAP-P0-2`** | **Zone A 零堆分配脑裂**：`collections_lowering.rs:146-254` 的 `BoundedVec` 底层仍用堆 `Vec::with_capacity`；`gift-runtime-ledger/src/collections/det_collections.rs` 已有 `no_std` 零堆实现未接入 | `S3`：切换至 `no_std` 零堆静态 SoA 契约，并由 Gate 0（`gift-mk-src-za`）与 Gate 2（`gift-mk-memir`）强制零堆分配与 `<= 16 KiB` 栈界 |
| **`GAP-P0-3`** | **后端总冲突**：4 套 `Rust-0` 发射器交织（`~37K LOC`）；Direct-IR 后端（`Wasm-Det`/`RV64IMAC`/`Cranelift`）在全仓为 0 命中 | `S4`：已收口至统一 `gift-codegen` 多目标 Direct-IR 发射器（ELF64/PE64/Mach-O64/RV64/Wasm-Det/SPIR-V/Cranelift），并将 `Rust-0` 降级为可选三区弹射与 `giftc bindgen` 互操作目标 |
| **`GAP-P0-4`** | **Wall 2 双轨重复与 `syn` 绑定**：`gift-verifier` 与 `gift-kernel-checker` 各自维护 `rust0_ast_verifier.rs` 且依赖 `syn = "3.0.10"` | `S1`：**已闭环**——彻底剥离 `syn`/`sha2`，建成 `gift-tcb-core`（0 外部依赖）+ 12 领域微核 + `gift-verdict-mux` + `gift-verifier` 物理气隙孤岛 |
| **`GAP-P0-5`** | **前端 5 套词法器分裂**：`lib.rs` 导出 30 词旧 `core_lexer`；全仓 22 处调用宽容 `unified_lexer::lex(` 放行旧版 `@` 属性注解，严格 `lex_strict_p1(` 调用为 0 | `S2`：**已闭环**——收口至单一 21 词（17 全局 + 2 上下文 + 2 循环）严格 `LL(1)` `gift-syntax` 前端，词法层硬拒 `@`、`;`、`/* */`、`?.` 与 `unsafe` |
| **`GAP-P0-6`** | **核心下界算法 0 命中**：`LexBFS=0`、`Octagon=0`、`AARA=0`、`CEGAR=0`；`perceus_reuse_lower.rs` 仍静默回退 `CowFallback` | `S3`：已落盘零依赖核心算法（Chordal LexBFS-PEO + George-Appel IRC、E-Graph、SCCP/GVN/LICM、GCM、Polyhedral/SLP）并在 `gift-mk-memir` 强制 Zone A `cow_fallback_count == 0` |
| **`GAP-P0-7`** | **OS 生存与标准库 0 命中 + 伪 `zeroize`**：`gift-security/src/lib.rs:272-290` 手写 `black_box` 清零循环，工业级商用免费轮子默认未接入 | `S4`/`S5`：确立 4 级 Anti-NIH 商用免费轮子隔离宪法（`default-features = false`），规范 `SecretArena` 不可消除零化与 `SIGTERM` 双环退出语义 |
| **`GAP-P0-8`** | **Lean 4 停在 L1 抽象模型**：71 个叶模块 0 `sorry`，尚无源码提取与 `L3` 翻译验证 | `S5`/`S6`：已扩展至 **96 个 Lean 4 文件 / 1,775 条公开定理**（0 `sorry`、0 自定义 `axiom`，含 Level 2 线协议/IR 精化与 T0 常量校验）；Level 3 机械提取持续追踪于 `OPEN_GAPS.md` |

## 3. 机器融合锚点清单（`machine/repo_fused/` 历史索引）

- `machine/repo_fused/stdlib_58_manifest.json`：历史基线仓 58 个 `std/*.gift` 标准库模块（6,342 行）全量签名与哈希索引。
- `machine/repo_fused/contracts_index.json`：历史基线仓 7 份 `contracts/*` 契约索引。
- `machine/repo_fused/repo_diagnostics_crosswalk.json`：保留历史基线仓 231 条诊断的导入状态（`DIRECT_MATCH` 3 / `MAPPED_TO_V1` 111 / `RETIRED_LEGACY` 117）。这些计数覆盖导入记录，现行诊断语义须以 `machine/diagnostics_v1.json` 及实际发出阶段为准。
- `machine/repo_fused/repo_governance_fusion.json`：历史治理快照（`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、`BOUNDARY_MANIFEST.json`）。
- `machine/repo_fused/repo_extra_anchors.json`：索引历史参考锚点、自举编译器源码 `compiler/zone_*/*.gift` 以及 `GAP-P0-1`/`GAP-P0-2` 修复锚点（`subprocess.rs`、`det_collections.rs`）。
- `machine/proof_registry_v1.json`：证明注册表机读索引；现行全量 Lean 4 证明树包含 **96 个 `.lean` 文件 / 1,775 条公开定理**（`lake build` + `lake exe axiom-check` 0 `sorry`、0 自定义 `axiom`）。
