# Gift 核心产品与运行时不变量规范

本文档确立 Gift 编译器控制面、验证定型链路、三区运行期隔离边界、`EB-1`–`EB-3` 边缘边界契约、双时态账本与运行时系统的核心不变量及定量界限。所有 11-Crate 工作区组件（成员真值见根 [`Cargo.toml`](../../Cargo.toml)，分层拓扑见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)）均 **必须（MUST）** 维护下述不变量。

> **历史模块退役说明**：早期兼容核 `gift-author-kernel` 已依据 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 正式退役，不再属于活跃 11-Crate 工作区；其留存的控制面语义与资格约束已完整吸收至本文档与当前统一编译管线。

## 1. 认知权与规范权分离不变量

- 外部启发式推理系统（如 LLM）与核内确定性验证系统严格解耦；只有通过形式化文法、静态类型/效应检查及 Wall 2 证书复核的产物方具备规范效力。
- 展示摘要、文件路径与测试辅助桩不创造权限或验证证据；所有完成声明严格区分设计态、源码态、局部测试、全量门禁与发布状态。

## 2. M0 封闭核心与控制面不变量（`SEC-INV-1`–`SEC-INV-5`）

- **M0 五项不可约控制原语**：状态与不变式、迁移与效应边界、冲突保全与归责（Belnap–Dunn 四值双格 + MUS/MCS）、因果依赖与传递失效、诚实停机与主权升级（`UnresolvedHole`、`ResourceLimit`）。
- **`SEC-INV-1`（权威单一性）**：机器可读清单与核验状态为唯一事实来源，禁止多头权威写入。
- **`SEC-INV-2`（持久化可恢复性）**：所有长流程状态机与账本迁移须具备幂等重放与崩溃前像恢复能力。
- **`SEC-INV-3`（单调栅栏保护）**：跨纪元、租约与外部派发操作必须携带单调递增栅栏令牌（Fencing Token），拒绝陈旧写入。
- **`SEC-INV-4`（失效封闭隔离）**：缺失绑定、证据不足或超预算时必须诚实返回结构化停机码（`NeedsSurfaceBinding` / `ResourceLimit`），禁止静默降级放行。
- **`SEC-INV-5`（零残余安全退役）**：历史组件须在吸收全部有效不变量并验证零活跃消费者后物理退役。

## 3. 定型资格链（`Q0`–`Q7`）、五种完成态与窄原生宿主契约

- **五种完成态**：严格区分 `Designed`（规范已冻结）、`Implemented`（源码已落地）、`LocallyVerified`（本地测试通过）、`GateCertified`（全量静态/编译/证明门禁通过）与 `Released`（已发布归档）。
- **定型资格链（`Q0`–`Q7`）**：从需求结构化（`Q0`）、文法与类型合法性（`Q1`–`Q2`）、Wall 1 求解与 Wall 2 独立复核（`Q3`–`Q4`）、确定性仿真与双时态账本校验（`Q5`–`Q6`）到生产运行态准入（`Q7`）逐级递增，严禁跨级签发。
- **窄原生宿主契约**：Zone C 原生宿主仅通过受控 `port` / `HostCall` 端口与 `Untrusted<T>` 污点入口向核心层提供能力，禁止向 `core_m0` 泄漏任意环境权威。

## 4. 三区隔离运行期不变量矩阵（Zone A / Zone B / Zone C）

依据 [`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)、[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)，Gift 运行时与编译器自举体系严格划分为三个物理正交分区，强制单向依赖拓扑 `Zone C (app_host) -> Zone B (dist_m2) -> Zone A (core_m0)`，禁止逆向依赖或跨区越权访问：

| 运行分区 | 逻辑域标识 | 内存、栈与资源界限 | 确定性、数值与安全红线 | 跨区接口与故障隔离不变量 |
| :--- | :--- | :--- | :--- | :--- |
| **Zone A（纯核运行区）** | `core_m0` | 严格零堆分配（`&State` / `&mut StepScratch` 双缓冲 ABI + Perceus `rc == 1` 原地复用）；静态传递调用图栈深严格遵守目标派生关系定律 `<= target.thread_stack_bytes / 4`（由 `gift.toml [limits.core_m0].max_step_stack_bytes` 显式配置，嵌入式 64 KiB 目标档位派生值为 16 KiB，杜绝全局写死常数）；显式加权燃料必停机。 | `#![forbid(unsafe_code)]`、零 Panic、零原始浮点（仅精确 `DecLit`/`SciLit` 与定点语义）、零 FFI、禁用非确定性哈希迭代；受独立 2 依赖 `{syn, sha2}` 纯 SHA-256 Wall 2（`crates/gift-verifier/`）完整 22 操作码 `GFC1 v2`（`0x00` fail-closed）复验。 | 仅接受静态已校验输入与经净化签发的 `CoreM0Ingress<T>` 见证；严禁反向依赖 Zone B/C 或持有隐式外部环境权威。 |
| **Zone B（托管编排与增量区）** | `dist_m2` | 允许托管堆分配与受控有界递归；承载持久 CPS 状态机检查点（`GSP2`）与双向调试源映射（`GFTSPAN2`，与 `GSP2` 职责严格正交）、递归 CST/AST/HIR/MIR 图遍与 Salsa 风格增量记忆化查询表。 | 严禁直接触发未声明的 OS、网络、文件系统或子进程系统调用；全部外部输入须以不可变快照注入；增量计算与全量重算及 DST 三端重放必须按位等价。 | 强制四态恢复格 `Outcome4<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）、5 级幂等格（`L0`–`L4`）与 CALM 单调屏障；经 `DistM2Ingress<T>` 接纳外部已净化数据并调用 Zone A 纯核。 |
| **Zone C（原生宿主与 FFI 防火墙区）** | `app_host` | 承载非形式化原生后端（`RustCrate`、`CFfi`、`ZigFfi`、`InlineAsm`、`CudaKernel`）、OS/CLI I/O、LSP 传输、外部 SMT 求解器与原生代码生成子进程。 | 显式隔离 `TotalF64` 浮点运算与宿主非确定性；外部异常与原始载荷不得直接跨越边界，须经 `crates/gift-security/` 防火墙收容与脱敏。 | 强制实施**四重 FFI 防火墙不变量**：(1) 全部返回值自动包裹 `Untrusted<T>`，须经 `Untrusted::validate` 签发 `Validated<T>` 后方可入核；(2) 跨边界调用由 `catch_unwind` 收容并映射为封闭脱敏 `PanicKind`，彻底阻断 `Secret<T>` 借 Panic 文本侧信道外泄；(3) 异常统一收敛至 `HostFailure`（`Panic`/`Timeout`/`FuelExhausted`/`TaintRejected`/`AdapterError`），并以确定性虚拟时钟 `DeadlineBudget` 与 `FuelBudget` 执行 `within`；(4) 异常触发 `QuarantineLedger` 自动隔离受损句柄，满足 Lean 4 机械化证明的 `core_m0` 零污染性质。 |

## 5. 边缘边界契约（`EB-1`–`EB-3`）

依据 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 的词典序约束多目标帕累托统一理论（$\operatorname{lex-min}(V_1(L), \mathbf{J}_2(L))$）与双半圆证伪闭环，Priority-1 硬约束可行域 $F = \{L \mid V_1(L) = 0\}$ 严格优先于 Priority-2 边缘工程权衡。所有工具链、规范与演进路线 **必须（MUST）** 遵守以下三项锁定边界契约：

| 边界编号 | 锁定主题 | 强制规范契约与量化锚点 | 禁止越界项与诚实边界 |
| :---: | :--- | :--- | :--- |
| **`EB-1`** | **原生最优语法 vs 通用 LLM 预训练先验** | 锁定 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 的 P-1 零重载 22 关键字表层（`16` 全局 + `4` 上下文 + `2` 循环域），保持 `type`/`unit`/`fn`/`decide` 四元严格零重载，并保留 `when` 与 `bind` 以获取永久 $O(\|\mathcal{C}\|)$ 语料结构收益；通用 LLM 的先验分布偏移统一由外部摊销 $O(1)$ 边界吸收，即仓库根目录 `< 450`-Token [`llms.txt`](../../llms.txt) 上下文协议与 [`SPEC-M5`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) 的 1-step 确定性 JSON 修复回路。 | **禁止**为迎合历史预训练先验恢复 `let`/`var`/`mut`/`pub`/`use`/`entity`/`if`/`while`/`return`/`async`/`await` 等 Class B 机械样板词；依据 $\mathcal{T}_{11}$ 经验诚实划界，特定模型的真实 `pass@1` 与修复收敛率须由 Stage 4 `Gift-Eval-50` 实测，不得以理论推导冒充实证结论。 |
| **`EB-2`** | **编译器混合自举三区切分** | 锁定 **Zone A（`core_m0`，约 60%）/ Zone B（`dist_m2`，约 30%）/ Zone C（`app_host`，约 10%）** 三区混合自举架构配比锚点：词法、LL(1) 解析与规范格式化、双向类型/效应/守恒检查及 Wall 2 `GFC1` 复验核归属 Zone A；递归 CST/AST/HIR/MIR 图遍、Salsa 增量查询与多文件诊断渲染归属 Zone B；OS/CLI I/O、LSP 传输、外部 SMT（`z3`/`cvc5`）与 LLVM/`rustc` 桥接归属 Zone C。 | 否决“100% Zone A 纯核自举”与“100% Zone C 放弃自举”两类极端；比例为职责划分锚点而非僵化行号配额，强制门禁为单向依赖与三区职责零越界。 |
| **`EB-3`** | **分阶段工程切线** | 结合 [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md) 锁定三阶段不可逾越切线：**`v0.1`（五目标纵向主干）** 率先闭合词法/LL(1) 解析与格式化、HIR/Phase 1 类型与效应检查、最小 MIR、Wall 2 `GFC1` + `#![no_std]` 零 `unsafe` Rust-0 发射及确定性 VM/`giftc check\|build\|run` + 1-step JSON 修复；**`v0.5`（生产核心）** 补齐三区隔离与 FFI 防火墙、Phase 2 可判定 SMT、Salsa/LSP、DST 逐比特等价及 Zone A 首批自举；**`v1.0`（完整生态）** 闭合 `EB-2` 全量混合自举、多目标发射、`edition` 零停机演化、Pass-5 因果 UI 与 `1.0` 线协议冻结。 | 在 `v0.1` 五目标纵向主干未全部通过强制退出门禁前，**禁止**向主干合入任何 `v0.5` 或 `v1.0` 的横向扩张代码（如增量缓存层、完整 LSP 传输层或多目标 SDK 发射器）。 |

## 6. 双时态账本、运行时与运维控制面不变量

- **双时态与守恒不变量**：`crates/gift-runtime-ledger/` 维护业务时间与记录时间双时态轨迹、`always`/`keep` 线性守恒与 GDPR 加密销毁墓碑（`GFSHRED1`）不破坏因果哈希链。
- **四路恢复与幂等代数**：强制 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` 偏序与 `CommittedOk -> Compensated` 原子墓碑，防止重试与补偿撕裂外部副作用。
- **确定性执行**：核心运行时禁用非确定性哈希迭代，确保同种子 DST 按位重放一致。

## 7. 需求与证据分离原则

- 规范需求声明（`docs/spec/`）与机械验证证据（`proofs/lean4/`、Rust 源码字面量及测试日志）物理分离并双向锚定（详见 [`INFORMATION_REPRESENTATION_STANDARD.md`](../spec/INFORMATION_REPRESENTATION_STANDARD.md)）。
- 任何尚未落地的条款必须显式登记为开放缺口，不得以规范文本或登记条目冒充实现证据。

## 8. 工程协作、定量界限与打包卫生

- 仅 Class 1（物理/数学/协议定律）作为不可变硬边界，全部 Class 2 可调工程阈值收敛于 `gift.toml [limits.*]`，永久禁止任何任意 LOC 行数上限或魔法数字天花板；仓库信息组织遵循「双核真相源 + 极薄三视图 + 仓库内零丢失确定性投影 + 反熵增机械棘轮」，深度融合进现有主文档。
- 严格遵守 [`docs/GOVERNANCE.md`](../GOVERNANCE.md) 中的单写者集成、托管 CI 预算、纯 ASCII 路径与零构建残留归档纪律。
